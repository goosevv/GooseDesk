use crate::{App, Icon, Lang, W, focus_after_render};
use leptos::{leptos_dom::helpers::window_event_listener, prelude::*};
use wasm_bindgen::JsCast;

const CHOICES: [(Lang, &str, &str); 3] = [
    (Lang::Ru, "RU", "Русский"),
    (Lang::Uk, "UK", "Українська"),
    (Lang::En, "EN", "English"),
];

fn choice(lang: Lang) -> usize {
    CHOICES.iter().position(|item| item.0 == lang).unwrap_or(0)
}

#[component]
pub(super) fn LanguagePicker(a: App) -> impl IntoView {
    let open = RwSignal::new(false);
    let focused = RwSignal::new(0usize);
    let focus_item = move |index| {
        focused.set(index);
        focus_after_render(match index {
            1 => "#goosedesk-language-uk",
            2 => "#goosedesk-language-en",
            _ => "#goosedesk-language-ru",
        });
    };
    let show_picker = move || {
        open.set(true);
        focus_item(choice(a.lang.get_untracked()));
    };
    let close_and_focus = move || {
        open.set(false);
        focus_after_render("#goosedesk-language-trigger");
    };
    let outside = window_event_listener(leptos::ev::pointerdown, move |event| {
        if open.get_untracked() {
            let inside = event
                .target()
                .and_then(|v| v.dyn_into::<web_sys::Element>().ok())
                .and_then(|v| v.closest(".language-picker").ok().flatten())
                .is_some();
            if !inside {
                open.set(false);
            }
        }
    });
    on_cleanup(move || outside.remove());
    view! {
        <div class="language-picker"
            on:focusout=move|e|{
                if e.related_target().and_then(|v|v.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|v|v.closest(".language-picker").ok().flatten().is_none()){
                    open.set(false);
                }
            }
            on:keydown=move|e|{
                match e.key().as_str() {
                    "Escape" if open.get_untracked()=>{
                        e.prevent_default();
                        e.stop_propagation();
                        close_and_focus();
                    }
                    "ArrowDown" | "ArrowUp" | "Home" | "End" => {
                        let current=focused.get_untracked();
                        if !open.get_untracked() {
                            show_picker();
                        } else {
                            let next=match e.key().as_str(){
                                "ArrowDown"=>(current+1)%3,
                                "ArrowUp"=>(current+2)%3,
                                "Home"=>0,
                                _=>2,
                            };
                            focus_item(next);
                        }
                        e.prevent_default();
                        e.stop_propagation();
                    }
                    "Tab" if open.get_untracked() => {
                        // Restore the trigger first; the browser then performs ordinary Tab order.
                        if let Some(trigger)=web_sys::window().and_then(|w|w.document())
                            .and_then(|doc|doc.get_element_by_id("goosedesk-language-trigger"))
                            .and_then(|e|e.dyn_into::<web_sys::HtmlElement>().ok()) {
                            let _=trigger.focus();
                        }
                        open.set(false);
                    }
                    _=>{}
                }
            }>
            <button class="language-button" type="button" id="goosedesk-language-trigger"
                aria-label=move||a.s(W::Language) aria-haspopup="menu" aria-controls="goosedesk-language-menu"
                aria-expanded=move||open.get().to_string()
                on:click=move|_| if open.get_untracked(){close_and_focus();}else{show_picker();}>
                <Icon name="globe"/>
                <span>{move||CHOICES[choice(a.lang.get())].2}</span>
                <small>{move||CHOICES[choice(a.lang.get())].1}</small>
                <Icon name="chevron-down"/>
            </button>
            <Show when=move||open.get()>
                <div id="goosedesk-language-menu" class="language-menu" role="menu" aria-label=move||a.s(W::Language)>
                    {CHOICES.into_iter().enumerate().map(|(index,(language,code,name))|view!{
                        <button type="button" role="menuitemradio" class="language-option"
                            id=format!("goosedesk-language-{}",language.code())
                            aria-checked=move||(a.lang.get()==language).to_string()
                            tabindex=move||if focused.get()==index{0}else{-1}
                            on:focus=move|_|focused.set(index)
                            on:click=move|_|{a.choose_lang(language);close_and_focus();}>
                            <span class="language-code">{code}</span><span>{name}</span>
                            <span class="language-check" aria-hidden="true">{move||(a.lang.get()==language).then(||view!{<Icon name="check"/>})}</span>
                        </button>
                    }).collect_view()}
                </div>
            </Show>
        </div>
    }
}
