use super::{Card, Point};
use crate::Lang;
use std::{collections::HashSet, sync::Arc};

#[derive(Clone, Copy)]
pub(super) struct SelectionBox {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl SelectionBox {
    fn between(a: Point, b: Point) -> Self {
        Self {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: a.0.abs_diff(b.0) as i32,
            h: a.1.abs_diff(b.1) as i32,
        }
    }

    fn hits(self, card: &Card) -> bool {
        let (x, y) = card.anchor;
        self.x <= x + card.width
            && x <= self.x + self.w
            && self.y <= y + card.half_height
            && y - card.half_height <= self.y + self.h
    }
}

#[derive(Clone)]
pub(super) struct Marquee {
    pub pointer: i32,
    pub revision: u64,
    down: Point,
    anchor: Point,
    cards: Arc<Vec<(String, Card)>>,
    pub rect: Option<SelectionBox>,
    pub hits: Arc<HashSet<String>>,
}

impl Marquee {
    pub fn new(
        pointer: i32,
        revision: u64,
        down: Point,
        anchor: Point,
        cards: Vec<(String, Card)>,
    ) -> Self {
        Self {
            pointer,
            revision,
            down,
            anchor,
            cards: Arc::new(cards),
            rect: None,
            hits: Arc::default(),
        }
    }

    pub fn extend(&mut self, screen: Point, world: Point) {
        if self.rect.is_none()
            && self.down.0.abs_diff(screen.0) < 4
            && self.down.1.abs_diff(screen.1) < 4
        {
            return;
        }
        let rect = SelectionBox::between(self.anchor, world);
        self.hits = Arc::new(
            self.cards
                .iter()
                .filter(|(_, card)| rect.hits(card))
                .map(|(id, _)| id.clone())
                .collect(),
        );
        self.rect = Some(rect);
    }
}

pub(super) struct Copy {
    pub hint: &'static str,
    pub selected: &'static str,
    pub undo: &'static str,
    pub save_error: &'static str,
    pub undo_error: &'static str,
}

pub(super) fn copy(lang: Lang) -> Copy {
    match lang {
        Lang::Ru => Copy {
            hint: "Удерживайте Ctrl или ⌘ и тяните из пустой области, чтобы выделить карточки. Shift+Пробел выделяет карточку с клавиатуры; стрелки перемещают выделенное, Esc снимает выделение.",
            selected: "Выделено карточек",
            undo: "Отменить перемещение карточек",
            save_error: "Не удалось сохранить позицию. Карточки вернулись на прежние места.",
            undo_error: "Не удалось отменить перемещение. Обновите карту и попробуйте снова.",
        },
        Lang::Uk => Copy {
            hint: "Утримуйте Ctrl або ⌘ і тягніть від порожньої ділянки, щоб виділити картки. Shift+Пробіл виділяє картку з клавіатури; стрілки переміщують виділені картки, Esc знімає виділення.",
            selected: "Виділено карток",
            undo: "Скасувати переміщення карток",
            save_error: "Не вдалося зберегти позицію. Картки повернулися на попередні місця.",
            undo_error: "Не вдалося скасувати переміщення. Оновіть карту й спробуйте ще раз.",
        },
        Lang::En => Copy {
            hint: "Hold Ctrl or Command and drag from blank space to select cards. Use Shift+Space to select a focused card, arrow keys to move selected cards, and Escape to clear.",
            selected: "Cards selected",
            undo: "Undo card move",
            save_error: "Could not save the move. The cards returned to their previous positions.",
            undo_error: "Could not undo the move. Reload the map and try again.",
        },
    }
}
