use crate::{App, Icon, W, focus_after_render, put_setting, setting, trap_tab};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "goosedesk.motion.v1";

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    #[default]
    System,
    On,
    Off,
}
impl Mode {
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Speed {
    Fast,
    #[default]
    Normal,
    Slow,
}
impl Speed {
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Normal => "normal",
            Self::Slow => "slow",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub(crate) mode: Mode,
    pub(crate) speed: Speed,
    pub(crate) controls: bool,
    pub(crate) panels: bool,
    pub(crate) lines: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::System,
            speed: Speed::Normal,
            controls: true,
            panels: true,
            lines: true,
        }
    }
}
impl Preferences {
    pub(crate) fn load() -> Self {
        setting(STORAGE_KEY)
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default()
    }
    fn update(a: App, f: impl FnOnce(&mut Self)) {
        let mut v = a.motion.get_untracked();
        f(&mut v);
        if let Ok(json) = serde_json::to_string(&v) {
            put_setting(STORAGE_KEY, &json);
        }
        a.motion.set(v);
    }
}

#[component]
pub(crate) fn Trigger(a: App) -> impl IntoView {
    view! {
        <button id="motion-settings-trigger" type="button" class="icon-button" aria-haspopup="dialog"
            title=move||a.s(W::MotionOpen) aria-label=move||a.s(W::MotionOpen)
            on:click=move|_|{a.motion_open.set(true);focus_after_render(".motion-mode input:checked");}>
            <Icon name="settings-2"/>
        </button>
    }
}

#[component]
pub(crate) fn Settings(a: App) -> impl IntoView {
    let close = move || {
        a.motion_open.set(false);
        focus_after_render("#motion-settings-trigger");
    };
    let sample = RwSignal::new(0u32);
    view! {
        <div class="modal-backdrop motion-backdrop" on:click=move|_|close()>
            <section class="modal motion-settings" role="dialog" aria-modal="true" aria-labelledby="motion-title"
                on:click=|e|e.stop_propagation()
                on:keydown=move|e|match e.key().as_str() {"Escape"=>{e.prevent_default();e.stop_propagation();close();},"Tab"=>trap_tab(e),_=>{}}>
                <header class="motion-heading"><div><h2 id="motion-title">{move||a.s(W::MotionSettings)}</h2>
                    <p>{move||a.s(W::MotionDevice)}</p></div>
                    <button type="button" class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|close()><Icon name="close"/></button>
                </header>
                <fieldset class="motion-mode"><legend>{move||a.s(W::MotionMode)}</legend><div class="motion-options">
                    {[(Mode::System,W::MotionSystem),(Mode::On,W::MotionOn),(Mode::Off,W::MotionOff)].map(|(value,label)|view!{
                        <label><input type="radio" name="motion-mode" value=value.token() prop:checked=move||a.motion.get().mode==value
                            on:change=move|_|Preferences::update(a,|v|v.mode=value)/><span>{move||a.s(label)}</span></label>
                    })}</div></fieldset>
                <fieldset class="motion-channels" disabled=move||a.motion.get().mode==Mode::Off>
                    <legend>{move||a.s(W::MotionChannels)}</legend>
                    {[(W::MotionControls,"controls"),(W::MotionPanels,"panels"),(W::MotionLines,"lines")].map(|(label,key)|view!{
                        <label><span>{move||a.s(label)}</span><input type="checkbox" name=key
                            prop:checked=move||{let v=a.motion.get();match key{"controls"=>v.controls,"panels"=>v.panels,_=>v.lines}}
                            on:change=move|e|{let enabled=event_target_checked(&e);Preferences::update(a,|v|match key{"controls"=>v.controls=enabled,"panels"=>v.panels=enabled,_=>v.lines=enabled});}/></label>
                    })}
                </fieldset>
                <fieldset class="motion-speed" disabled=move||a.motion.get().mode==Mode::Off>
                    <legend>{move||a.s(W::MotionSpeed)}</legend><div class="motion-options">
                    {[(Speed::Fast,W::MotionFast),(Speed::Normal,W::MotionNormal),(Speed::Slow,W::MotionSlow)].map(|(value,label)|view!{
                        <label><input type="radio" name="motion-speed" value=value.token() prop:checked=move||a.motion.get().speed==value
                            on:change=move|_|Preferences::update(a,|v|v.speed=value)/><span>{move||a.s(label)}</span></label>
                    })}</div></fieldset>
                <div class="motion-sample-row">
                    <button class="secondary" type="button" on:click=move|_|sample.update(|v|*v=v.wrapping_add(1))>{move||a.s(W::MotionTry)}</button>
                    <div class="motion-sample" aria-hidden="true"><For each=move||[sample.get()] key=|v|*v children=move|v|view!{
                        <svg data-played=if v==0 {"no"} else {"yes"} viewBox="0 0 130 24" width="130" height="24" fill="none">
                            <rect class="sample-control" x="2" y="3" width="36" height="18" rx="5"/>
                            <path class="sample-line" d="M40 12h47" stroke-dasharray="4 5"/>
                            <rect class="sample-panel" x="90" y="3" width="36" height="18" rx="5"/>
                            <path d="M99 12h17" stroke="currentColor" stroke-linecap="round"/>
                        </svg>
                    }/></div>
                </div>
                <div class="modal-actions"><button class="secondary" type="button" on:click=move|_|{Preferences::update(a,|v|*v=Preferences::default()); sample.set(0);}>{move||a.s(W::MotionReset)}</button>
                    <button class="primary" type="button" on:click=move|_|close()>{move||a.s(W::Close)}</button></div>
            </section>
        </div>
    }
}
