//! User-initiated downloads only. File options never change AI exports.
//! PNG draws a separate image of the layout, not the view, DOM, zoom or camera.
use crate::{
    App, Icon, Lang, W, api, canvas, focus_after_render, model::Tree, put_setting, setting, status,
    trap_tab,
};
use leptos::prelude::*;
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Blob, CanvasRenderingContext2d as Context, Document, Element, HtmlCanvasElement, HtmlElement,
    Node, PointerEvent,
};

const MAX_SIDE: f64 = 8192.0;
const MAX_PIXELS: f64 = 16_000_000.0; // ~64 MB RGBA, ~128 MB peak while making a crop.
const MIN_SCALE: f64 = 0.52;
const PADDING: f64 = 86.0; // includes the Bezier overhang of edges pointing left
const HEAD: f64 = 64.0;
const CARD_H: f64 = 70.0;

type Result<T> = std::result::Result<T, JsValue>;
fn document() -> Result<Document> {
    web_sys::window()
        .and_then(|w| w.document())
        .ok_or(JsValue::NULL)
}

fn filename(title: &str, extension: &str, region: bool) -> String {
    let safe: String = title
        .trim()
        .chars()
        .take(70)
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = safe.trim_end_matches([' ', '.']);
    format!(
        "GooseDesk{}{}.{extension}",
        if name.is_empty() {
            String::new()
        } else {
            format!(" - {name}")
        },
        if region { " (crop)" } else { "" }
    )
}

#[derive(Clone, Copy)]
enum Format {
    Markdown,
    Full,
    Crop,
}

const TITLE_SETTING: &str = "goosedesk.export.tree-title";
const STATUS_SETTING: &str = "goosedesk.export.task-statuses";
const THEME_SETTING: &str = "goosedesk.export.png-theme";

#[derive(Clone, Copy)]
struct Options {
    title: bool,
    statuses: bool,
    dark: bool,
}

#[component]
pub(crate) fn TreeExport(a: App) -> impl IntoView {
    let open = RwSignal::new(false);
    let pending = RwSignal::new(false);
    let include_title = RwSignal::new(setting(TITLE_SETTING).as_deref() != Some("false"));
    let include_statuses = RwSignal::new(setting(STATUS_SETTING).as_deref() != Some("false"));
    let theme = RwSignal::new(setting(THEME_SETTING).unwrap_or_default());
    let crop = StoredValue::new_local(None::<(HtmlCanvasElement, String)>);
    let choosing = RwSignal::new(false);
    let allowed = move || {
        !pending.get() && !a.busy.get() && a.preview.get().is_none() && !a.tree.get().is_empty()
    };
    let start = move |format| {
        open.set(false);
        focus_after_render(".tree-export-trigger");
        let (project, tree) = a.ids();
        if pending.get_untracked() || a.busy.get_untracked() || a.preview.get_untracked().is_some()
        {
            return;
        }
        let snapshot =
            a.ws.with_untracked(|w| w.as_ref()?.tree(&project, &tree).cloned());
        let Some(snapshot) = snapshot else {
            return;
        };
        a.error.set(String::new());
        pending.set(true);
        let options = Options {
            title: include_title.get_untracked(),
            statuses: include_statuses.get_untracked(),
            dark: theme.with_untracked(|value| match value.as_str() {
                "light" => false,
                "dark" => true,
                _ => a.dark.get_untracked(),
            }),
        };
        let file_title = if options.title {
            snapshot.title.clone()
        } else {
            String::new()
        };
        let lang = a.lang.get_untracked();
        spawn_local(async move {
            match format {
                Format::Markdown => {
                    let scope = (project, tree);
                    let result =
                        api::tree_markdown(&scope.0, &scope.1, options.title, options.statuses)
                            .await;
                    if pending.try_get_untracked().is_none() || a.ids() != scope {
                        let _ = pending.try_set(false);
                        return;
                    }
                    match result {
                        Ok(text) => {
                            let result = match crate::export_save::text(
                                &text,
                                "text/markdown;charset=utf-8",
                            ) {
                                Ok(blob) => {
                                    crate::export_save::save(
                                        &blob,
                                        &filename(&file_title, "md", false),
                                        lang.code(),
                                    )
                                    .await
                                }
                                Err(error) => Err(error),
                            };
                            crate::export_save::report(a, result);
                        }
                        Err(err) => a.fail(err, W::ExportFailed),
                    }
                    if a.ids() == scope {
                        focus_after_render(".tree-export-trigger");
                    }
                }
                Format::Full | Format::Crop => match render(&snapshot, options, lang) {
                    Ok(image) if matches!(format, Format::Full) => {
                        save_png(image, filename(&file_title, "png", false), a, pending);
                        return;
                    }
                    Ok(image) => {
                        crop.set_value(Some((image, filename(&file_title, "png", true))));
                        choosing.set(true);
                    }
                    Err(warning) => a.error.set(a.label(warning).into()),
                },
            }
            let _ = pending.try_set(false);
        });
    };
    view! {
        <div class="tree-export"
            on:focusout=move|e| {
                let parent=e.current_target().and_then(|el|el.dyn_into::<Element>().ok());
                let focus=e.related_target().and_then(|el|el.dyn_into::<Node>().ok());
                if !parent.zip(focus).is_some_and(|(parent,focus)|parent.contains(Some(&focus))) { open.set(false); }
            }
            on:keydown=move|e| if e.key()=="Escape" && open.get_untracked() {
                e.stop_propagation();open.set(false);focus_after_render(".tree-export-trigger");
            }>
            <button type="button" class="tree-export-trigger" aria-expanded=move||open.get().to_string()
                aria-controls="tree-export-options" disabled=move||!allowed()
                on:click=move|_|open.update(|value|*value=!*value)>
                <Icon name="download"/>{move||a.s(if pending.get(){W::ExportPreparing}else{W::ExportTree})}
            </button>
            <div id="tree-export-options" class="tree-export-options" hidden=move||!open.get()||!allowed()>
                <fieldset class="tree-export-inclusions">
                    <legend>{move||a.s(W::ExportOptions)}</legend>
                    <label><input type="checkbox" prop:checked=move||include_title.get()
                        on:change=move|e|{
                            let selected=event_target_checked(&e);
                            put_setting(TITLE_SETTING,if selected{"true"}else{"false"});
                            include_title.set(selected);
                        }/>{move||a.s(W::ExportIncludeTitle)}</label>
                    <label><input type="checkbox" prop:checked=move||include_statuses.get()
                        on:change=move|e|{
                            let selected=event_target_checked(&e);
                            put_setting(STATUS_SETTING,if selected{"true"}else{"false"});
                            include_statuses.set(selected);
                        }/>{move||a.s(W::ExportIncludeStatuses)}</label>
                    <label class="tree-export-theme"><span>{move||a.s(W::ExportPngTheme)}</span>
                        <select prop:value=move||theme.with(|v|match v.as_str(){"light"=>"light","dark"=>"dark",_=>"auto"})
                            on:change=move|e|{
                                let style=event_target_value(&e);
                                put_setting(THEME_SETTING,&style);
                                theme.set(style);
                            }>
                            <option value="auto">{move||a.s(W::ExportCurrentTheme)}</option>
                            <option value="light">{move||a.s(W::ExportLightTheme)}</option>
                            <option value="dark">{move||a.s(W::ExportDarkTheme)}</option>
                        </select>
                    </label>
                </fieldset>
                <button type="button" data-export-format="markdown" on:click=move|_|start(Format::Markdown)>{move||a.s(W::ExportMarkdown)}</button>
                <button type="button" data-export-format="png" on:click=move|_|start(Format::Full)>{move||a.s(W::ExportPng)}</button>
                <button type="button" data-export-format="region" on:click=move|_|start(Format::Crop)>{move||a.s(W::ExportRegion)}</button>
            </div>
        </div>
        <Show when=move||choosing.get()>
            <CropDialog a crop choosing pending/>
        </Show>
    }
}

#[derive(Clone, Copy)]
struct Region {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}
impl Region {
    fn between((x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> Self {
        Self {
            left: x1.min(x2),
            top: y1.min(y2),
            right: x1.max(x2),
            bottom: y1.max(y2),
        }
    }
    fn size(self) -> (f64, f64) {
        (self.right - self.left, self.bottom - self.top)
    }
    fn pixels(self, width: u32, height: u32) -> (f64, f64, f64, f64) {
        let (w, h) = (f64::from(width), f64::from(height));
        let x = (self.left * w).floor();
        let y = (self.top * h).floor();
        (
            x,
            y,
            (self.right * w).ceil() - x,
            (self.bottom * h).ceil() - y,
        )
    }
    fn nudge(mut self, dx: f64, dy: f64, resize: bool) -> Self {
        if resize {
            self.right = (self.right + dx).clamp((self.left + 0.01).min(1.0), 1.0);
            self.bottom = (self.bottom + dy).clamp((self.top + 0.01).min(1.0), 1.0);
        } else {
            let dx = dx.clamp(-self.left, 1.0 - self.right);
            let dy = dy.clamp(-self.top, 1.0 - self.bottom);
            self.left += dx;
            self.right += dx;
            self.top += dy;
            self.bottom += dy;
        }
        self
    }
}
fn point(e: &PointerEvent, area: &Element) -> (f64, f64) {
    let r = area.get_bounding_client_rect();
    (
        ((f64::from(e.client_x()) - r.left()) / r.width().max(1.)).clamp(0., 1.),
        ((f64::from(e.client_y()) - r.top()) / r.height().max(1.)).clamp(0., 1.),
    )
}

#[component]
fn CropDialog(
    a: App,
    crop: StoredValue<Option<(HtmlCanvasElement, String)>, LocalStorage>,
    choosing: RwSignal<bool>,
    pending: RwSignal<bool>,
) -> impl IntoView {
    let region = RwSignal::new(None::<Region>);
    let drag = RwSignal::new(None::<(i32, (f64, f64))>);
    let holder = NodeRef::<leptos::html::Div>::new();
    let preview_size = crop
        .with_value(|image| {
            image.as_ref().map(|(canvas, _)| {
                let width = f64::from(canvas.width());
                let vh = 54. * width / f64::from(canvas.height().max(1));
                format!("width:min(100%,{width}px,{vh}vh)")
            })
        })
        .unwrap_or_default();
    let close = move || {
        choosing.set(false);
        crop.set_value(None);
        focus_after_render(".tree-export-trigger");
    };
    holder.on_load(move |el| {
        crop.with_value(|image| {
            if let Some((canvas, _)) = image {
                let _ = el.insert_before(canvas, el.first_child().as_ref());
            }
        });
    });
    focus_after_render(".tree-export-preview");
    view! {
        <div class="modal-backdrop tree-export-crop-layer">
          <section class="modal tree-export-crop" role="dialog" aria-modal="true" aria-labelledby="tree-export-region-title"
              on:keydown=move|e|match e.key().as_str() {
                  "Escape"=>{e.stop_propagation();close();}
                  "Tab"=>trap_tab(e),
                  _=>{}
              }>
            <div class="modal-top">
              <h2 id="tree-export-region-title">{move||a.s(W::ExportRegion)}</h2>
              <button class="icon-button" type="button" aria-label=move||a.s(W::Close) on:click=move|_|close()><Icon name="close"/></button>
            </div>
            <p id="tree-export-region-guide">{move||a.s(W::ExportRegionGuide)}</p>
            <div class="tree-export-preview" role="group" aria-label=move||a.s(W::Map) aria-describedby="tree-export-region-guide" tabindex="0" node_ref=holder style=preview_size
              on:keydown=move|e| {
                  let (dx,dy)=match e.key().as_str(){"ArrowLeft"=>(-0.025,0.),"ArrowRight"=>(0.025,0.),"ArrowUp"=>(0.,-0.025),"ArrowDown"=>(0.,0.025),_=>return};
                  let r=region.get_untracked().unwrap_or(Region::between((0.25,0.25),(0.75,0.75)));
                  e.prevent_default();region.set(Some(r.nudge(dx,dy,e.shift_key())));
              }
              on:pointerdown=move|e:PointerEvent| {
                  if e.button()!=0 || drag.get_untracked().is_some(){return;}
                  let Some(el)=e.current_target().and_then(|x|x.dyn_into::<HtmlElement>().ok()) else{return};
                  if el.set_pointer_capture(e.pointer_id()).is_err(){return;}
                  let _=el.focus();e.prevent_default();
                  let start=point(&e,&el);drag.set(Some((e.pointer_id(),start)));
                  region.set(Some(Region::between(start,start)));
              }
              on:pointermove=move|e:PointerEvent| {
                  if let Some((_,start))=drag.get_untracked().filter(|(id,_)|*id==e.pointer_id())
                      && let Some(el)=e.current_target().and_then(|x|x.dyn_into::<Element>().ok())
                  { region.set(Some(Region::between(start,point(&e,&el)))); }
              }
              on:pointerup=move|e:PointerEvent| {
                  if let Some((_,start))=drag.get_untracked().filter(|(id,_)|*id==e.pointer_id()) {
                      drag.set(None);
                      if let Some(el)=e.current_target().and_then(|x|x.dyn_into::<Element>().ok()) {
                          let r=Region::between(start,point(&e,&el));region.set(Some(r));
                      }
                  }
              }
              on:pointercancel=move|e:PointerEvent|if drag.get_untracked().is_some_and(|(id,_)|id==e.pointer_id()) {drag.set(None);region.set(None);}
              on:lostpointercapture=move|e:PointerEvent|if drag.get_untracked().is_some_and(|(id,_)|id==e.pointer_id()) {drag.set(None);region.set(None);}>
              <div class="tree-export-region" aria-hidden="true" hidden=move||region.get().is_none()
                style=move||region.get().map(|r|{let (w,h)=r.size();format!("left:{}%;top:{}%;width:{}%;height:{}%",r.left*100.,r.top*100.,w*100.,h*100.)}).unwrap_or_default()></div>
            </div>
            <div class="modal-actions">
              <button type="button" class="secondary" on:click=move|_|close()>{move||a.s(W::Cancel)}</button>
              <button type="button" class="secondary" disabled=move||region.get().is_none() on:click=move|_|region.set(None)>{move||a.s(W::ExportRegionReset)}</button>
              <button type="button" class="primary" data-export-format="crop-download"
                disabled=move||drag.get().is_some()||region.get().is_none_or(|r|{let (w,h)=r.size();w<0.007||h<0.007})
                on:click=move|_|{
                    let Some(r)=region.get_untracked() else{return;};
                    let Some((source,name))=crop.get_value() else{return;};
                    let (x,y,w,h)=r.pixels(source.width(),source.height());
                    let out=bitmap(w as u32,h as u32).and_then(|(out,ctx)|{
                        ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&source,x,y,w,h,0.,0.,w,h)?;
                        Ok(out)
                    });
                    close();
                    match out {
                        Ok(out)=>{pending.set(true);save_png(out,name,a,pending);}
                        Err(_)=>a.error.set(a.label(W::ExportFailed).into()),
                    }
                }><Icon name="download"/>{move||a.s(W::ExportRegionDownload)}</button>
            </div>
          </section>
        </div>
    }
}

fn bitmap(w: u32, h: u32) -> Result<(HtmlCanvasElement, Context)> {
    let out: HtmlCanvasElement = document()?.create_element("canvas")?.dyn_into()?;
    out.set_width(w);
    out.set_height(h);
    let ctx = out.get_context("2d")?.ok_or(JsValue::NULL)?.dyn_into()?;
    Ok((out, ctx))
}

fn save_png(image: HtmlCanvasElement, name: String, a: App, pending: RwSignal<bool>) {
    let png = image.clone();
    let callback = Closure::once_into_js(move |blob: Option<Blob>| {
        image.set_width(1);
        image.set_height(1); // Release the raster as soon as encoding finishes.
        let lang = a.lang.get_untracked().code();
        spawn_local(async move {
            let result = match blob {
                Some(blob) => crate::export_save::save(&blob, &name, lang).await,
                None => Err(W::ExportWriteFailed),
            };
            crate::export_save::report(a, result);
            if pending.try_set(false).is_some() {
                focus_after_render(".tree-export-trigger");
            }
        });
    });
    if png.to_blob(callback.unchecked_ref()).is_err() {
        png.set_width(1);
        png.set_height(1);
        a.error.set(a.label(W::ExportFailed).into());
        let _ = pending.try_set(false);
    }
}

fn resolution(w: f64, h: f64) -> Option<(u32, u32, f64)> {
    // Floor both bitmap sides rather than overshooting the budget due to rounding.
    let scale = 2.0_f64
        .min(MAX_SIDE / w)
        .min(MAX_SIDE / h)
        .min((MAX_PIXELS / (w * h)).sqrt());
    if !scale.is_finite() || scale < MIN_SCALE {
        return None;
    }
    Some((
        (w * scale).floor() as u32,
        (h * scale).floor() as u32,
        scale,
    ))
}

fn render(tree: &Tree, options: Options, lang: Lang) -> std::result::Result<HtmlCanvasElement, W> {
    let Options {
        title,
        statuses,
        dark,
    } = options;
    let mut display = tree.clone();
    if statuses {
        display.mark_frozen_for_display();
    }
    let mut positions = canvas::base_layout(&display);
    let layout = canvas::Layout::load(&tree.id);
    for p in &mut positions {
        if let Some((x, y)) = layout.offset(&tree.id, &p.node.id) {
            p.x += x;
            p.y += y;
        }
    }
    let mut bounds = (0., 0., 320., 0.);
    if !positions.is_empty() {
        bounds = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for p in &positions {
            bounds.0 = bounds.0.min(f64::from(p.x));
            bounds.1 = bounds.1.min(f64::from(p.y) - CARD_H / 2.);
            bounds.2 = bounds.2.max(f64::from(p.x + p.width));
            bounds.3 = bounds.3.max(f64::from(p.y) + CARD_H / 2.);
        }
    }
    let (left, top, right, bottom) = bounds;
    let w = (right - left + PADDING * 2.).max(480.);
    let h = (bottom - top + PADDING * 2. + HEAD).max(270.);
    let (pw, ph, s) = resolution(w, h).ok_or(W::ExportTooLarge)?;
    let (bitmap, ctx) = bitmap(pw, ph).map_err(|_| W::ExportFailed)?;
    let (bg, card, ink, muted, line) = if dark {
        ("#1d1e21", "#292a2e", "#eff0f3", "#b8bac1", "#6a6d76")
    } else {
        ("#f3f8ff", "#fff", "#182c46", "#4b607b", "#758ca8")
    };
    let draw = || -> Result<()> {
        ctx.scale(s, s)?;
        ctx.set_fill_style_str(bg);
        ctx.fill_rect(0., 0., w, h);
        ctx.set_fill_style_str(muted);
        ctx.set_font("600 12px system-ui, sans-serif");
        ctx.fill_text("GOOSEDESK", 32., 29.)?;
        if title {
            ctx.set_fill_style_str(ink);
            ctx.set_font("600 24px system-ui, sans-serif");
            fit_text(&ctx, &tree.title, 32., 60., w - 64., 1, 20.)?;
        }
        let x_offset = PADDING - left;
        let y_offset = PADDING + HEAD - top;
        ctx.translate(x_offset, y_offset)?;
        let lookup: HashMap<_, _> = positions.iter().map(|p| (p.node.id.as_str(), p)).collect();
        ctx.set_line_width(2.);
        ctx.set_line_cap("round");
        for link in &tree.links {
            if let (Some(from), Some(to)) = (
                lookup.get(link.source_id.as_str()),
                lookup.get(link.target_id.as_str()),
            ) {
                let points = canvas::connections::supplementary_curve(
                    (from.x, from.y, from.width),
                    (to.x, to.y, to.width),
                );
                draw_edge(
                    &ctx,
                    points,
                    statuses.then_some(to.node.status.as_str()),
                    dark,
                    line,
                    Some(muted),
                )?;
            }
        }
        for p in &positions {
            if let Some(parent) = p.node.parent_id.as_deref().and_then(|id| lookup.get(id)) {
                let (x0, y0, x1, y1) = (parent.x + parent.width, parent.y + 1, p.x, p.y + 1);
                let bend = canvas::link_bend(x0, x1);
                let points = [(x0, y0), (x0 + bend, y0), (x1 - bend, y1), (x1, y1)];
                draw_edge(
                    &ctx,
                    points,
                    statuses.then_some(p.node.status.as_str()),
                    dark,
                    line,
                    None,
                )?;
            }
        }
        // Cards must keep their solid borders, even when the last edge is dashed.
        ctx.set_line_dash(&js_sys::Array::new().into())?;
        for p in &positions {
            let (x, y, w) = (
                f64::from(p.x),
                f64::from(p.y) - CARD_H / 2.,
                f64::from(p.width),
            );
            round_rect(&ctx, x, y, w, CARD_H);
            ctx.set_fill_style_str(card);
            ctx.fill();
            ctx.set_stroke_style_str(line);
            ctx.set_line_width(1.25);
            ctx.stroke();
            ctx.set_fill_style_str(ink);
            ctx.set_font("600 15px system-ui, sans-serif");
            fit_text(&ctx, &p.node.title, x + 12., y + 21., w - 24., 2, 17.)?;
            if statuses {
                let color = match (dark, p.node.status.as_str()) {
                    (true, "doing") => "#75d493",
                    (false, "doing") => "#32894f",
                    (true, "frozen") => "#a6c7ff",
                    (false, "frozen") => "#2e5d9c",
                    (true, "done") => "#a1c8c9",
                    (false, "done") => "#407876",
                    (true, _) => "#e7ba54",
                    (false, _) => "#a57310",
                };
                ctx.set_fill_style_str(color);
                ctx.begin_path();
                ctx.arc(x + 16., y + 56., 3.5, 0., std::f64::consts::TAU)?;
                ctx.fill();
                ctx.set_fill_style_str(muted);
                ctx.set_font("12px system-ui, sans-serif");
                ctx.fill_text(status(lang, &p.node.status), x + 26., y + 60.)?;
            }
        }
        if positions.is_empty() {
            ctx.set_fill_style_str(muted);
            ctx.set_font("14px system-ui, sans-serif");
            let text = crate::text(lang, W::EmptyTree);
            fit_text(&ctx, text, 0., 0., w - 2. * PADDING, 2, 18.)?;
        }
        Ok(())
    };
    draw().map_err(|_| W::ExportFailed)?;
    Ok(bitmap)
}

/// Raster equivalents of the map's status colors and dash patterns. There is
/// no animation in a PNG; only the current tree's local endpoints are drawn.
fn draw_edge(
    ctx: &Context,
    points: [(i32, i32); 4],
    status: Option<&str>,
    dark: bool,
    neutral: &str,
    arrow_color: Option<&str>,
) -> Result<()> {
    let stroke = match (dark, status) {
        (_, None) => neutral,
        (false, Some("todo")) => "#896900",
        (true, Some("todo")) => "#e7ba54",
        (false, Some("frozen")) => "#3a68a5",
        (true, Some("frozen")) => "#8db8f6",
        (false, _) => "#287346",
        (true, _) => "#75d493",
    };
    let dash: &[f64] = match status {
        Some("todo" | "doing") => &[4., 6.],
        _ => &[],
    };
    let dash = dash
        .iter()
        .copied()
        .map(JsValue::from_f64)
        .collect::<js_sys::Array>();
    ctx.set_line_dash(&dash.into())?;
    ctx.set_stroke_style_str(stroke);
    let [(x0, y0), (cx, cy), (dx, dy), (x1, y1)] =
        points.map(|(x, y)| (f64::from(x), f64::from(y)));
    ctx.begin_path();
    ctx.move_to(x0, y0);
    ctx.bezier_curve_to(cx, cy, dx, dy, x1, y1);
    ctx.stroke();
    if let Some(color) = arrow_color {
        // The curve ends horizontally from whichever side has room.
        let base = x1 - 7.5 * (x1 - dx).signum();
        ctx.set_fill_style_str(color);
        ctx.begin_path();
        ctx.move_to(x1, y1);
        ctx.line_to(base, y1 - 3.75);
        ctx.line_to(base, y1 + 3.75);
        ctx.close_path();
        ctx.fill();
    }
    Ok(())
}

fn round_rect(ctx: &Context, x: f64, y: f64, w: f64, h: f64) {
    let r = 9.;
    let (right, bottom) = (x + w, y + h);
    ctx.begin_path();
    ctx.move_to(x + r, y);
    ctx.line_to(right - r, y);
    ctx.quadratic_curve_to(right, y, right, y + r);
    ctx.line_to(right, bottom - r);
    ctx.quadratic_curve_to(right, bottom, right - r, bottom);
    ctx.line_to(x + r, bottom);
    ctx.quadratic_curve_to(x, bottom, x, bottom - r);
    ctx.line_to(x, y + r);
    ctx.quadratic_curve_to(x, y, x + r, y);
    ctx.close_path();
}

// Wrap/preserve labels where possible; cap only visible text, never the Markdown data.
fn fit_text(
    ctx: &Context,
    text: &str,
    x: f64,
    y: f64,
    max: f64,
    rows: usize,
    gap: f64,
) -> Result<()> {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = clean.chars().peekable();
    for row in 0..rows {
        let mut line = String::new();
        while let Some(&c) = chars.peek() {
            line.push(c);
            if ctx.measure_text(&line)?.width() > max {
                line.pop();
                break;
            }
            chars.next();
        }
        if row + 1 == rows && chars.peek().is_some() {
            line.push('…');
            while ctx.measure_text(&line)?.width() > max && line.chars().count() > 1 {
                line.pop();
                line.pop();
                line.push('…');
            }
        }
        ctx.fill_text(line.trim(), x, y + row as f64 * gap)?;
        if chars.peek().is_none() {
            break;
        }
    }
    Ok(())
}
