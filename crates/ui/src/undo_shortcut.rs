//! One physical-key route for server-side edits and the active canvas layout.
use crate::{App, api};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, KeyboardEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutUndo {
    Applied,
    NotApplicable,
    Blocked,
}

#[derive(Clone, Copy)]
pub(crate) struct Runtime {
    pub(crate) state: RwSignal<Option<api::UndoState>>,
    pub(crate) layout: RwSignal<Option<Callback<(), LayoutUndo>>>,
}

impl Runtime {
    pub(crate) fn new() -> Self {
        Self {
            state: RwSignal::new(None),
            layout: RwSignal::new(None),
        }
    }
}

pub(crate) fn refresh(a: App, revision: u64) {
    spawn_local(async move {
        if let Ok(state) = api::undo_state().await
            && a.ws.with_untracked(|w| w.as_ref().map(|w| w.revision)) == Some(revision)
            && state.revision == revision
        {
            a.undo_runtime.get_value().state.set(Some(state));
        }
    });
}

pub(crate) fn history(a: App, tracked: bool) -> Option<bool> {
    let revision = if tracked {
        a.ws.with(|w| w.as_ref().map(|w| w.revision))
    } else {
        a.ws.with_untracked(|w| w.as_ref().map(|w| w.revision))
    }?;
    let state = if tracked {
        a.undo_runtime.get_value().state.get()
    } else {
        a.undo_runtime.get_value().state.get_untracked()
    }?;
    (state.revision == revision).then_some(state.available)
}

/// Return false when an applicable server edit is newer than the last group
/// drag. No timestamp needed: a drag at the current revision happened after
/// the workspace edit that produced that revision.
pub(crate) fn layout_first(
    layout_revision: Option<u64>,
    revision: u64,
    history: Option<bool>,
) -> bool {
    layout_revision == Some(revision) || history == Some(false)
}

fn undo_key(key: &str, code: &str) -> bool {
    key.eq_ignore_ascii_case("z") || (code == "KeyZ" && matches!(key, "я" | "Я"))
}

pub(crate) fn dispatch(a: App, event: &KeyboardEvent) {
    if event.default_prevented()
        || event.repeat()
        || event.is_composing()
        || event.alt_key()
        || event.shift_key()
        || event.ctrl_key() == event.meta_key()
        || !undo_key(&event.key(), &event.code())
        || a.busy.get_untracked()
        || a.preview.with_untracked(|p| p.is_some())
    {
        return;
    }
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let editing = |el: Element| {
        el.closest("input,textarea,select,[role=textbox],[role=combobox],[contenteditable]:not([contenteditable=false])")
        .ok().flatten().is_some()
    };
    if event.target().and_then(|v|v.dyn_into::<Element>().ok()).is_some_and(editing)
        || document.active_element().is_some_and(editing)
        || document.query_selector(".modal-backdrop,.window-confirm,.update-dialog,[role=dialog][aria-modal=true]:not([hidden]),[role=menu]:not([hidden]),[role=listbox]:not([hidden]),[aria-haspopup=listbox][aria-expanded=true]").ok().flatten().is_some()
    {
        return;
    }
    let used = match a
        .undo_runtime
        .get_value()
        .layout
        .get_untracked()
        .and_then(|callback| callback.try_run(()))
    {
        Some(LayoutUndo::Applied) => true,
        Some(LayoutUndo::Blocked) => false,
        Some(LayoutUndo::NotApplicable) | None => history(a, false) == Some(true) && a.undo(),
    };
    if used {
        event.prevent_default();
    }
}

#[cfg(test)]
mod tests {
    use super::{layout_first, undo_key};
    #[test]
    fn russian_layout_uses_its_z_position_without_capturing_qwertz_redo() {
        assert!(undo_key("z", "KeyY"));
        assert!(undo_key("я", "KeyZ"));
        assert!(!undo_key("y", "KeyZ"));
    }
    #[test]
    fn latest_applicable_action_wins_without_using_an_old_layout_on_unknown_state() {
        assert!(layout_first(Some(5), 5, Some(true)));
        assert!(!layout_first(Some(4), 5, Some(true)));
        assert!(!layout_first(None, 5, Some(true)));
        assert!(!layout_first(Some(4), 5, None));
        assert!(layout_first(Some(4), 5, Some(false)));
    }
}
