# Controls in the Atlas

Buttons stay in place: a blue fill marks the primary action, a quiet outlined surface marks the secondary. Hover and press change the surface, while keyboard focus uses a visible ring. Disabled controls retain their native semantics and danger actions retain their own color. No ambient pulse or glow. Design reference: [Unslop, by Damir Sokolovsky](https://github.com/heydamir/unslop).

Open **Animation settings** (sliders icon in the title bar). **System** is the default and follows the operating system's reduced-motion preference live. **On** explicitly allows decorative motion; **Off** removes it. Button feedback, menu/dialog entrances and animated map routes can each be disabled separately. Speed controls duration, never completion of a real action. The sample plays only when requested; reset restores system mode, normal speed and all categories.

Preferences are stored locally under `goosedesk.motion.v1`. They do not enter a workspace transfer, AI prompt, PNG or Markdown. A stationary dashed edge still means planned (yellow) or active (green); done is solid green and frozen is solid blue.

## Implementation decision

- [CSS transitions](https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_transitions/Using_CSS_transitions) and [prefers-reduced-motion](https://developer.mozilla.org/en-US/docs/Web/CSS/@media/prefers-reduced-motion) cover these WebView interactions without acquiring a runtime library. The opt-in is expressed on the app shell; no OS polling or global animation override.
- [Motion mini](https://motion.dev/docs/animate) is a reasonable later option for imperative orchestration. [Anime.js](https://animejs.com/documentation/animation/) also offers WAAPI animations. Neither improves this small set of independent state transitions.
- `crates/ui/src/motion.rs` owns preferences and the accessible dialog. `crates/ui/controls-motion.css` owns policy and timing. `crates/ui/tests/controls-motion-smoke.cjs` drives the local server and compiled Leptos app in Chromium.
