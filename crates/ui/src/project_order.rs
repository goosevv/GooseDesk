//! Sidebar order is the persisted Workspace project vector, not a view-only sort.
use crate::{App, W, Workspace};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, PointerEvent};

const MIN_DRAG: u32 = 5;
const EDGE_SCROLL: i32 = 18;

#[derive(Clone)]
struct Drag {
    id: String,
    revision: u64,
    pointer: i32,
    source: usize,
    from: (i32, i32),
    at: (i32, i32),
    moved: bool,
    gap: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Reorder {
    a: App,
    allowed: Signal<bool>,
    drag: RwSignal<Option<Drag>>,
}

impl Reorder {
    pub(super) fn new(a: App) -> Self {
        let allowed = Signal::derive(move || {
            !a.busy.get()
                && a.preview.with(Option::is_none)
                && a.dialog.with(Option::is_none)
                && a.canvas_dialog.with(Option::is_none)
                && a.project_action.with(Option::is_none)
                && !a.finder.get()
                && !a.daily_open.get()
                && !a.transfer_open.get()
                && a.ws
                    .with(|ws| ws.as_ref().is_some_and(|w| w.projects.len() > 1))
        });
        let reorder = Self {
            a,
            allowed,
            drag: RwSignal::new(None),
        };
        Effect::new(move |_| {
            if !allowed.get() {
                reorder.cancel();
            }
        });
        reorder
    }

    pub(super) fn enabled(self) -> bool {
        self.allowed.get()
    }

    fn allowed_now(self) -> bool {
        self.allowed.get_untracked()
            && web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| {
                    document
                        .query_selector(".update-dialog,.window-confirm")
                        .ok()
                        .flatten()
                })
                .is_none()
    }

    pub(super) fn start(self, id: String, event: PointerEvent) {
        if event.button() != 0
            || !event.is_primary()
            || !self.allowed_now()
            || self.drag.with_untracked(Option::is_some)
        {
            return;
        }
        let Some((revision, source)) = self.a.ws.with_untracked(|w| {
            let w = w.as_ref()?;
            let source = w.projects.iter().position(|p| p.id == id)?;
            Some((w.revision, source))
        }) else {
            return;
        };
        let Some(grip) = element(event.current_target()) else {
            return;
        };
        if grip.set_pointer_capture(event.pointer_id()).is_err() {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        let at = (event.client_x(), event.client_y());
        self.drag.set(Some(Drag {
            id,
            revision,
            pointer: event.pointer_id(),
            source,
            from: at,
            at,
            moved: false,
            gap: None,
        }));
    }

    pub(super) fn dragging(self) -> bool {
        self.drag
            .with(|drag| drag.as_ref().is_some_and(|drag| drag.moved))
    }

    pub(super) fn is_origin(self, id: &str) -> bool {
        self.drag.with(|drag| {
            drag.as_ref()
                .is_some_and(|drag| drag.moved && drag.id == id)
        })
    }

    pub(super) fn marker(self, index: usize, len: usize) -> &'static str {
        match self
            .drag
            .with(|drag| drag.as_ref().and_then(|drag| drag.gap))
        {
            Some(gap) if gap == index => "before",
            Some(gap) if gap == len && index + 1 == len => "after",
            _ => "",
        }
    }

    pub(super) fn move_pointer(self, event: PointerEvent) {
        let Some(mut drag) = self.drag.get_untracked() else {
            return;
        };
        if drag.pointer != event.pointer_id() {
            return;
        }
        if !self.allowed_now() {
            self.cancel();
            return;
        }
        drag.at = (event.client_x(), event.client_y());
        drag.moved |= drag
            .at
            .0
            .abs_diff(drag.from.0)
            .max(drag.at.1.abs_diff(drag.from.1))
            >= MIN_DRAG;
        if drag.moved {
            event.prevent_default();
            if let Some(rail) = element(event.current_target()) {
                let rect = rail.get_bounding_client_rect();
                let y = f64::from(drag.at.1);
                if contains(&rect, drag.at) {
                    let scroll = if y - rect.top() < f64::from(EDGE_SCROLL) {
                        -EDGE_SCROLL
                    } else if rect.bottom() - y < f64::from(EDGE_SCROLL) {
                        EDGE_SCROLL
                    } else {
                        0
                    };
                    if scroll != 0 {
                        rail.set_scroll_top(rail.scroll_top().saturating_add(scroll));
                    }
                }
                drag.gap = useful_gap(&rail, &drag);
            }
        }
        self.drag.set(Some(drag));
    }

    pub(super) fn update_scroll(self, event: web_sys::Event) {
        let Some(rail) = element(event.current_target()) else {
            return;
        };
        self.drag.update(|state| {
            if let Some(drag) = state.as_mut().filter(|d| d.moved) {
                drag.gap = useful_gap(&rail, drag);
            }
        });
    }

    pub(super) fn finish(self, event: PointerEvent) {
        let Some(drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == event.pointer_id())
        else {
            return;
        };
        event.prevent_default();
        self.cancel();
        if !drag.moved || !self.allowed_now() {
            return;
        }
        let at = (event.client_x(), event.client_y());
        if let Some(gap) = element(event.current_target()).and_then(|rail| hit_gap(&rail, at)) {
            self.apply(&drag.id, Some(drag.revision), |_, _| Some(gap));
        }
    }

    pub(super) fn cancel_pointer(self, event: PointerEvent) {
        if self
            .drag
            .with_untracked(|d| d.as_ref().is_some_and(|d| d.pointer == event.pointer_id()))
        {
            self.cancel();
        }
    }

    pub(super) fn cancel(self) -> bool {
        let old = self.drag.get_untracked();
        if let Some(drag) = old {
            self.drag.set(None);
            if let Some(handle) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(&format!("project-grip-{}", drag.id)))
            {
                let _ = handle.release_pointer_capture(drag.pointer);
            }
            true
        } else {
            false
        }
    }

    pub(super) fn nudge(self, id: &str, up: bool) {
        self.apply(id, None, |index, len| {
            if up {
                index.checked_sub(1)
            } else {
                (index + 1 < len).then_some(index + 2)
            }
        });
    }

    fn apply(
        self,
        id: &str,
        expected: Option<u64>,
        place: impl FnOnce(usize, usize) -> Option<usize>,
    ) {
        if !self.allowed_now() || self.drag.with_untracked(Option::is_some) {
            return;
        }
        let Some(mut workspace) = self.a.ws.get_untracked() else {
            return;
        };
        if expected.is_some_and(|revision| revision != workspace.revision) {
            self.a.error.set(self.a.label(W::Conflict).into());
            return;
        }
        let Some(index) = workspace.projects.iter().position(|p| p.id == id) else {
            return;
        };
        let Some(gap) = place(index, workspace.projects.len()) else {
            return;
        };
        if move_to_gap(&mut workspace, index, gap) {
            self.a
                .save_with_focus(workspace, None, Some(format!("project-row-{id}")));
        }
    }
}

fn element(target: Option<web_sys::EventTarget>) -> Option<Element> {
    target?.dyn_into().ok()
}

fn contains(rect: &web_sys::DomRect, at: (i32, i32)) -> bool {
    let (x, y) = (f64::from(at.0), f64::from(at.1));
    x >= rect.left() && x < rect.right() && y >= rect.top() && y < rect.bottom()
}

fn useful_gap(rail: &Element, drag: &Drag) -> Option<usize> {
    hit_gap(rail, drag.at).filter(|gap| *gap != drag.source && *gap != drag.source + 1)
}

fn hit_gap(rail: &Element, at: (i32, i32)) -> Option<usize> {
    if !contains(&rail.get_bounding_client_rect(), at) {
        return None;
    }
    let rows = rail.query_selector_all(".project-order-row").ok()?;
    let y = f64::from(at.1);
    for index in 0..rows.length() {
        let row: Element = rows.item(index)?.dyn_into().ok()?;
        let rect = row.get_bounding_client_rect();
        if y < rect.top() + rect.height() / 2. {
            return Some(index as usize);
        }
    }
    Some(rows.length() as usize)
}

fn move_to_gap(workspace: &mut Workspace, index: usize, gap: usize) -> bool {
    let total = workspace.projects.len();
    if index >= total || gap > total || index == gap || index + 1 == gap {
        return false;
    }
    let target = gap - usize::from(gap > index);
    let project = workspace.projects.remove(index);
    workspace.projects.insert(target, project);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    #[test]
    fn moves_only_the_requested_project_and_treats_adjacent_gaps_as_noops() {
        let mut workspace = Workspace {
            revision: 42,
            projects: ["a", "b", "c", "d"]
                .into_iter()
                .map(|id| Project {
                    id: id.into(),
                    title: "Same title".into(),
                    trees: Vec::new(),
                })
                .collect(),
        };
        let ids = |w: &Workspace| w.projects.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert!(!move_to_gap(&mut workspace, 1, 1));
        assert!(!move_to_gap(&mut workspace, 1, 2));
        assert!(!move_to_gap(&mut workspace, 1, 5));
        assert!(move_to_gap(&mut workspace, 3, 0));
        assert_eq!(ids(&workspace), ["d", "a", "b", "c"]);
        assert!(move_to_gap(&mut workspace, 0, 2));
        assert_eq!(ids(&workspace), ["a", "d", "b", "c"]);
        assert!(move_to_gap(&mut workspace, 1, 4));
        assert_eq!(ids(&workspace), ["a", "b", "c", "d"]);
        assert_eq!(workspace.revision, 42);
    }
}
