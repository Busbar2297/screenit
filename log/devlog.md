# Dev log

## M0 start
- Workspace of 17 crates + 3 apps + xtask compiles. AGENTS.md and docs written.

## Engine + harness
- Engine command modules (doc, editor, image, library, record, system, capture) + control protocol complete and tested against FakeScreen.
- testkit: golden diff (check_golden / assert_image_eq!), FakeScreen/Clipboard/Recorder, fake_session.
- CLI: commands --ids, exec, serve. panic_hunt + perf tests. xtask ci green.

## M4 recording
Media Foundation H.264 MP4 recorder (GDI-polled, pause-aware timestamps, window follow, cursor highlight/ripples) and IMFSourceReader frame reader; e2e records the fixture and decodes a frame.

## M5 webcam
CameraSource trait, composite_webcam (PiP shapes/corners/size, swap), record.pip/record.swap commands, MfRecorder compositing, FakeCamera.

## M6 effects
algo::fx (edges, reflection, spotlight, fade, watermark, perspective, page curl, canvas, trim, combine), codecs::encode_pdf, commands image.* + batch.convert + PDF export. Gaps: capture-info stamp, templates, print, bevel edges, true perspective quad, curl flap.

## M7 video editing
VideoWriter trait + MfVideoWriter; EditList-driven render (trim/cut/combine) via cached IMFSourceReader; animated GIF; video from images; e2e verifies durations. Gaps: narration, re-encodes (no lossless trim).

## M8 library/MCP/packaging
MCP stdio server (engine::mcp, cli mcp), library.share, egui library panel + video transport bar, xtask package (portable zip). Gaps: MSI installer, share-to-app.

## M9 ML-adjacent
Smart Redact (OCR + email/phone/card(Luhn)/ssn/ip/url scanners + custom terms, span-level boxes), OCR text replace, classical background removal (corner flood), time-lapse to MP4. Gaps: Simplify, Smart Move, printer capture; redact is OCR-accuracy bound; background removal is colour-based, not ML.

## UX pass
- Compact capture bar + editor + library (grouped by day/time, thumbnails) in one window; no console window; close/minimize parks in tray (off-screen tool window); tray All-in-One works while parked.
- Overlay: Esc / right-click cancels; HiDPI 1:1 rendering; drag previews match final shapes.
- Print Screen: registry PrintScreenKeyForSnippingEnabled=0 on start.

## UI revamp + Print Screen while another tool owns it
- theme.rs (dark palette, violet-to-cyan accent), icons.rs (painter-drawn vector icons, no assets), chrome.rs (launcher tiles, editor top bar, tool palette with single-key shortcuts, properties panel, status bar). Canvas centred with fit-to-window; Ctrl+wheel zoom. Overlay: hint pill, size badge, corner handles, 8x magnifier.
- Print Screen: platform/keyhook.rs. RegisterHotKey fails while another capture tool holds the key and WH_KEYBOARD_LL proved unreliable next to other hooks, so Raw Input (RIDEV_INPUTSINK, message-only window) is used; PrtSc often arrives as key-up only, so either edge fires, debounced 600 ms. Probe: `cargo run -p screenit-platform --example prtsc_probe`.
- Still open: when another capture tool also listens, both fire; Raw Input cannot swallow the key.

## Recording with voice and camera
- platform/audio.rs: WASAPI capture (microphone; system audio via render loopback), AUTOCONVERTPCM to 48 kHz stereo s16. record/audio.rs: AudioMixer sums sources onto the video clock. MfRecorder adds an AAC stream; video.probe reports audio tracks.
- platform/camera.rs: MfCamera (MF source reader on the first video capture device, RGB32), opened lazily, released by CameraSource::stop. New command record.devices.
- FIX: recorded MP4s were upside down in other players; writer and reader now both use the MF convention (positive stride = top-down).
- UI (ui-egui/recording.rs): Record tile, option chips (Microphone, System audio, Webcam, Cursor effects), record-mode overlay, 3-2-1 countdown, floating toolbar excluded from capture via WDA_EXCLUDEFROMCAPTURE (set SCREENIT_TOOLBAR_IN_CAPTURE=1 to screenshot it).
- Still open: record hotkeys, mic/camera picker, audio meters, audio playback in the player, region border while recording.

## Save location, Save As, Export MP4, sheared video frames
- Output folder is `<Pictures known folder>\screenIt` (SHGetKnownFolderPath), so it follows OneDrive redirection.
- platform/shell.rs: pictures_dir, output_dir, save_dialog (IFileSaveDialog), reveal (explorer /select).
- New command video.export. Export PNG, Save (.scit) and Export MP4 open a native Save As dialog; the status bar shows the full saved path plus "Show in folder".
- FIX: frames decoded from recordings whose width is not a multiple of 16 were sheared. The reader re-reads the output type after decoding, takes the pitch from IMF2DBuffer2::Lock2DSize and crops to MF_MT_MINIMUM_DISPLAY_APERTURE. e2e: odd_width_recording_decodes_without_shear.

## Naming and file format
- Product name **screenIt**; crates/binaries screenit-* / screenit; env vars SCREENIT_TOOLBAR_IN_CAPTURE, SCREENIT_BLESS, SCREENIT_HUNT_ROUNDS.
- Native format .scit (screenit_format::EXT); early .sxs project files still open (is_project).

## Dark title bar on launch, single instance
- platform::window::dark_title_bar sets DWMWA_USE_IMMERSIVE_DARK_MODE and forces SWP_FRAMECHANGED on the first frame (otherwise the caption stays light until the next activation change).
- platform/instance.rs: named mutex + auto-reset event. A second launch grants AllowSetForegroundWindow, signals the event and exits; the first instance shows and activates its window.

## Settings
- engine/settings.rs: versioned serde Settings (general, recording, ocr, presets) in %LOCALAPPDATA%\screenIt\settings.json, atomic write, corrupt file -> defaults, invalid values repaired. Commands settings.get/set/reset/open; presets persist on save/delete.
- ui-egui: View::Settings (gear in capture bar and top bar), live edits.

## After-capture mode
- general.after_capture editor|silent (Settings view). Silent skips the editor, still saves/copies/adds to the library, and returns the window to where it was; a preset with open_in_editor=false overrides. Settings::opens_editor is the single decision point.

## Start with Windows + MSI
- platform/autostart.rs: HKCU Run value `screenIt` = quoted current exe + --minimized (works for the portable EXE); Settings toggles it via Session.on_autostart (only on change). Registry is the truth at startup.
- --minimized parks the window in the tray on the first frame (created off-screen, no flash).
- `cargo xtask msi`: WiX v3.14 (downloaded to target/wix314), installer/screenit.wxs, per-user, Start Menu shortcut, STARTUP=1 default adds the Run value. Verified install/uninstall cleanup.

## OCR: Arabic/English and LM Studio
- capture: Ocr::recognize_lang/languages, LlmOcr trait, rtl_logical_order (Windows returns RTL words in visual order; reversed per RTL run).
- platform/ocr.rs: language selection (auto/en/ar) via TryCreateFromLanguage, clear error when the pack is missing.
- New crate screenit-llm (L5): OpenAI-compatible /v1/models + /v1/chat/completions, image downscaled to 2048px, 2MB response cap, timeouts; fake-server tests.
- engine: OcrJob (settings ocr.engine windows|llm|windows_then_llm), command ocr.info; UI runs OCR on a worker thread (editor Copy text button) and has a Test connection button. Verified live against LM Studio (gemma-4-e4b) with an Arabic+English image.

## Languages
- New crate screenit-i18n (L0): 28 bundled locale files (en, 24 EU languages, ar, ru, ja, zh-Hans) as flat TOML in crates/i18n/locales; English is the fallback, then the key. Overrides load from <exe>\locales then %LOCALAPPDATA%\screenIt\locales (Settings: Reload / Edit translations).
- Arabic: ar-reshaper (no ligatures: lam-alef glyphs are missing in system fonts) + unicode-bidi, so egui's LTR renderer shows it right; panels and rows mirror for RTL (h_row, start_layout, far_layout). System fallback fonts for ar/ja/zh installed per language.
- cargo xtask i18n checks keys used in code exist in en.toml and every locale is complete; package/msi ship the locales folder.
- Translations are machine-drafted, not natively reviewed.
- Verified visually via PrintWindow: ar (mirrored), ja, ru.

## 2K/4K recording
- record: OutputSize (native|1080p|1440p|2160p; longer side 1920/2560/3840, aspect kept, even, <=8192) on RecordConfig.size; record.start param size defaults from settings recording.output. UI start now also passes settings fps/codec.
- platform/dup.rs: DXGI Desktop Duplication per output (BGRA8 only; rotated/HDR/lost access fall back to GDI after 3 failures). First frame of a static desktop carries no image (LastPresentTime=0), so the staging texture is seeded from one GDI grab. ScreenSource::grab_stream (default = grab) is used by the recorder.
- mf.rs: hardware MFT first above 1080p with software fallback (retry on sharing violation), H.264 High + level by macroblock rate (4.0..5.2), bitrate 0.125 bpp capped at 100 Mbit/s (H.265 x0.6), threaded bilinear scaler, two-stage pipeline (grab | convert+write), 1 ms timer resolution during recording (default tick capped 30 fps loops near 24).
- Measured here: 2560x1600 native 57 fps at target 60, 28 at 30 (variable); 3840x2400 scaled 33 fps at target 45. 2560x1440 and 3840x2160 encode/decode tests check bar positions for shear.
- Examples: dup_probe (GDI vs DXGI ms/frame), rec_probe (record the primary monitor at a size).

## 2026-11-02 - LM Studio API key and Grab Text in the UI
- Added ocr.llm_api_key (Settings > Text recognition, masked field), sent as Bearer token (default lm-studio); test covers header and CR/LF stripping.
- Added Grab text tile on the capture bar and a top-bar button: pick an area or window on the frozen overlay, OCR it, copy to clipboard.
- 6 new i18n keys in all 28 locales (English fallback text except Arabic).
- Still open: translate the new keys; the key is stored in plain text in settings.json.

## 2026-11-02 - Grab text library, paste, Arabic font
- Grab text (open image or screen area) copies to the clipboard, stores a text entry in the library, and shows an always-on-top notice.
- Enabled the egui clipboard feature and added Paste buttons; Ctrl+V was a no-op because clipboard support was compiled out.
- Arabic UI uses Tahoma/Arial as the primary font so presentation forms draw. Latin inside Arabic strings stays in order.
- Still open: translate the newest keys; the API key is plain text in settings.json.

## 2026-11-02 - Arabic reads from the right
- Root cause: epaint 0.37 shapes with harfrust and reverses a whole run whose first letter is RTL (no paragraph bidi). Tahoma covers every character, so a line is one run and our visual-order string was reversed again ("neercS tnirP"). `i18n::display` now = `visual` (shape + bidi) then `for_shaper`, which pre-reverses the line (brackets swapped) so the pixels match; fallback-font locales reverse each Arabic run instead. Tests model the shaper.
- Status text, pills, capture button, combos, sidebar and toast now anchor on the right in Arabic.
- Simplified Arabic was tried as primary font: several presentation forms are empty boxes. Tahoma stays.
- Still open: a visual line that starts RTL but ends with a Latin letter would still be reversed; no such string ships.

## 2026-11-03 - In-app video playback was silent
- Critical: the player only asked for video frames (`video.frame`). The MP4's audio track was never opened, so the file was silent in the app and fine in any other player. `video.audio.play/pause/stop` now decode that track to 48 kHz stereo PCM on its own Media Foundation reader and play it through the default speakers (WASAPI render). Pause, scrub and close stop it; play starts again at the playhead.
- Settings `recording.microphone` and `recording.system_audio` were saved by the Settings page and ignored by the capture bar, which always started with both on. The chips now load from settings and both sides write the same two fields. Defaults stay off. A saved file with both false will show the chips off, so a new recording has no mic or system audio until one of them is turned on. Files already recorded are unchanged.

## 2026-11-03 - Scrolling capture UI and Hide secrets
- Scrolling: the stitcher now keeps sticky headers/footers once, ignores the scrollbar strip and tolerates 1% pixel noise (caret blink). New `capture.scroll.step` scrolls once and grabs one frame; the capture bar's Scrolling tile (and top-bar icon) pick a window/region, then drive begin/step/finish with a progress toast excluded from capture. Esc stops; 30 pages max in the UI.
- Hide secrets: `editor.hide_secrets` (scan + one-step editable blur objects) and `editor.redact.apply` (rects to blur objects). Finds: UI Automation password fields (`ScreenSource::secret_fields`, 300 ms deadline), OCR pattern scan (key/token formats, labelled values such as "Password: ...", masked runs), and an optional LM Studio text pass (`LlmOcr::complete_text`, `privacy.use_llm`, off by default).
- `privacy.auto_hide_secrets` (off by default) burns the cover into the pixels in `finish()` before clipboard/save/library; never uses the model. Settings has a Privacy tab; the editor top bar has a Hide secrets pill (worker thread).
- Still open: the scroll driver relies on wheel notches, so apps that ignore wheel input are not covered; secrets inside images with unusual fonts depend on OCR quality; translate the 21 new keys outside Arabic.

## 2026-11-03 - Scrolling Esc, huge image crash, installer shortcuts (0.2.4)
- Esc was only sampled between capture steps (~0.5 s each), so a tap was missed. `input::escape_pressed` also reads the "pressed since last call" bit.
- A 30-page capture was 2560x27710; the editor uploaded it as one texture, beyond the GPU limit (egui asserts on max_texture_side). The canvas now uploads `DocTex` tiles (<= min(4096, max_texture_side)); zoom floor 2%. `capture.scroll.step` also ends at 100 Mpx of frames.
- MSI: Start menu shortcut now sits in the Start list root; new Desktop shortcut (DESKTOP=0 skips).

## 2026-11-03 - Editor zoom and taskbar icon (0.2.5)
- Opening a library image lands in the editor already fitted, with zoom out / percent / zoom in / fit in the top bar (same controls as the side panel). Zoom floor is 2% in both places; the old side-panel floor of 10% turned a zoom-out click into a zoom-in on a tall capture.
- screenit.exe had no icon resource, and the taskbar button is recreated when the window leaves the tray, so it showed a blank page. The mark is drawn in icon_glyph.rs, embedded as icon 1 by build.rs, set on the window, and the process AppUserModelID is screenIt.
- Project rule: a finished, tested feature is committed and pushed to origin.

## 2026-11-03 - Hide secrets did not redraw (0.2.6)
- The button reported "hid N" because editor.redact.apply succeeded, but the UI called session.dispatch directly, so doc_rev never moved and the canvas kept the old texture. It now goes through UiApp::run, which bumps the revision before the same frame redraws.

## 2026-11-03 - Library Maximize was dimmed (0.2.9)
- Windows 11 draws Maximize grey on a window that cannot be resized. The library was fixed like the capture bar, so the button was visible and dead. The library is resizable now, same as the editor. The capture bar stays fixed.

## 2026-11-03 - About, and Maximize only in the editor (0.2.8)
- About (capture bar and the editor top bar) shows the version, opens https://github.com/Busbar2297/screenit, and scrolls the bundled credits.
- The window is created without a Maximize button. The button is added only while the editor is showing, and the window is restored when you leave the editor. On Windows 11 the square stays drawn on a resizable window, so every other view is also not resizable.

## 2026-11-03 - Recording frame can be seen and moved (0.2.7)
- There was no border once recording started, so the area was easy to lose and could not be moved. Four solid red bars now sit just outside the area (inside the screen when a side is at the edge) and are excluded from the capture. Dragging a bar calls record.move, which shifts the grab origin without changing the frame size.

## Arabic annotation text
- vector: text is now shaped + bidi-ordered (screenit_i18n::visual), drawn with Tahoma/Arial for Arabic glyphs, wrapped by layout_text, RTL lines right-aligned in a box.

## Object edit engine
- doc: Object.rotation, text boxes (width/height), rotation-aware bounds/hit-test, Object::resize with anchor. vector: rotated drawing via scratch raster. engine: editor.object.{text,resize,rotate,endpoint}. tests in engine/tests/object_edit.rs.

## 2026-11-04 - qa.ps1
- One script starts SonarQube when it is down, waits until it is up, and runs the quality gate. qa.md points the per-commit hook at that script.

## 2026-11-04 - Quality gate on each commit
- qa.md: start the local SonarQube, then a Git pre-commit hook runs cargo sonar-scanner and refuses the commit when the gate fails.

## 2026-11-04 - SonarQube
- Community Build 26.10 at E:\BitBucket\sonarqube-26.10.0.133078. Root Cargo.toml [workspace.metadata.sonar] is read by cargo sonar-scanner. First scan passed the quality gate: 25922 lines, 0 issues, 0.4% duplication. Token stays in SONAR_TOKEN.

## 2026-11-04 - Release 0.2.11
- Version bump for the editor layout fix and multi-format export.

## 2026-11-04 - Editor columns and image export
- Opening an image drew the properties panel on top of the picture. The editor now lays the tools, the picture and the properties in three columns that do not cover each other, and each column clips its own painting.
- Export (Ctrl+S) asks for PNG, JPEG, PDF, GIF, BMP, TIFF or WebP. The chosen type sets the file extension, and doc.export already encodes all of them.

## 2026-11-03 - Release 0.2.10
- Version bump for selectable, resizable and rotatable annotations, text boxes, and joined Arabic annotation text.

## 2026-11-03 selection UI
- Select tool: click/drag to move, 8 resize handles + rotate handle, Rotate left/right, Delete, live colour/width/fill edits on the selection (properties panel follows the selection).
- Text tool: drag a box, type in it (Latin/Arabic), box outline + handles show only while selected/editing; click away or Esc leaves just the text. Empty boxes are removed.
- Drag start uses press_origin (interact_pointer_pos is the current pointer). Canvas split into helpers (cognitive-complexity gate).
- Test tip: PowerShell drag scripts must call SetProcessDPIAware or cursor lands ~1.25x off.


## 2026-11-17 - Release 0.2.20
- Print Screen while minimized never built the capture screen, because eframe skips `ui` for an iconic window. Asking it to paint while minimized quit the process. Show the window without activating and park it off-screen for the capture, and accept Print Screen on key-up.
- Sign-in parks in the tray again (off-screen tool window, as in 0.2.15), like Snagit. The taskbar-minimize path from 0.2.16 to 0.2.18 is removed; the 0.2.15 yield and surface fixes still handle the startup foreground.

## 2026-11-17 - Release 0.2.18
- Sign-in used SW_MINIMIZE, which Windows ignores until the window has been focused, so the taskbar button stayed pressed until a focus in and out. Minimize with SW_SHOWMINNOACTIVE and give the foreground to the shell once it sticks.
- Print Screen created the capture window but could not raise it (SetForegroundWindow fails for a process started with Windows). Share input with the foreground thread. Do not move an already-minimized window; that saved the iconic position as the restore point.

## 2026-11-11 - Release 0.2.17
- Sign-in minimize went through ShowWindow, winit restored for a frame, and that frame was treated as the user opening the window. The next minimize parked at (-32000, -32000), so the taskbar button never showed anything. Ask the toolkit to minimize, at most three times, and only after the surface exists. Do not park off-screen until the user has opened the window once.

## 2026-11-11 - Release 0.2.16
- Sign-in (`--minimized`) stays a normal minimized taskbar button. The off-screen tray park was what left the icon highlighted with no window to focus.

## 2026-11-11 - Release 0.2.15
- Version bump so the installer replaces 0.2.14. Maximize no longer sticks on the old frame, a startup taskbar button can open the window, and library copy puts a video's first frame on the clipboard.

## 2026-11-11 - Startup taskbar button stuck
- winit writes WS_EX_APPWINDOW back after tray parking, so a window created off-screen at login keeps a highlighted taskbar button and SW_RESTORE snaps to (-32000, -32000). Repair the tool style, yield the foreground once, and show at a real position when the user clicks that button.

## 2026-11-11 - Maximize stall and library copy
- Minimizing a maximized window restores it maximized (WPF_RESTORETOMAXIMIZED), so one SW_RESTORE could not move it off-screen and the GL surface kept the old frame. Two restores, then replay WM_SIZE after a real size jump.
- Library cards keep a stable id so the right-click menu (Copy first) is not lost in the wrapped row. Copying a video puts its first frame on the clipboard.

## 2026-11-04 - Release 0.2.12
- Version bump for automatic updates from GitHub Releases.

## 2026-11-04 - Automatic updates from GitHub
- New crate screenit-update (L4, pure): Version, GitHub release JSON parser (drops drafts, foreign links), SHA256SUMS parser, Updater state machine (check, download + SHA-256 verify, install) over an UpdateHost trait, plus FakeHost.
- platform::update: WinHTTP host (system proxy, timeouts, size cap, .part rename); installing starts a temp copy of screenit.exe with --apply-update <msi> --wait-pid <pid>, which waits for the app, runs msiexec /qn keeping STARTUP/DESKTOP choices, and relaunches.
- Engine: Services.updater, settings.updates, commands app.update.{status,check,download,install,skip}; worker threads, daily "due" check driven by an hourly UiEvent::UpdateTick (first at 30 s).
- UI: strip above the status bar, pill in the compact launcher, Settings > Updates, About > Check for updates. 17 new i18n keys (11 languages translated, the rest English).
- xtask: msi writes release/SHA256SUMS.txt; new `cargo xtask release` (tag, push, GitHub release with CHANGELOG notes, upload msi/zip/sums via curl.exe + git credential).
- Open: 0.2.11 has no updater, so the first update has to be installed by hand; the first real end-to-end upgrade test needs the next released version. Releases without SHA256SUMS.txt are notify-only.

## 2026-11-05 - Scripts ignore unknown fields
- A model typo such as `automation_s_id` failed the whole plan. Script, step, selector and expectation parsing now ignore unknown fields.

## 2026-11-05 - Repair keeps trying and says what the model answered
- A repair reply with no step is now one used-up attempt (it asks again) and the final error quotes the reply. A server that refuses the screenshot gets the text-only prompt. The repair prompt carries only the step part of the schema and 30 controls so it fits a 4096-token model.

## 2026-11-05 - Do not take a quoted fragment for the script
- When the model thought aloud and ran out of room, a stray `{"type":...}` it quoted was parsed as the script ("unknown field type"). A script must now hold chapters and a repaired step must hold ction (the last such object wins); otherwise the error says the model ran out of room. Prompts also tell the model not to explain.

## 2026-11-05 - Keep tutorial prompts inside a 4096-token model window
- Plan failed with HTTP 400: the loaded model has a 4096-token context and the control list (now with rectangles) overflowed it. Planning lists at most 60 controls / 3000 chars without rectangles; repair lists 40 with rectangles and a screenshot capped at 896 px. Model error bodies (for example the context message) are now shown instead of a bare "400".

## 2026-11-05 - Planning ignores the mouse latch
- Planning waited on the mouse watcher, which still held the position of the previous run, so it ended with "stopped by the user" before the model answered. Planning now ends only on Stop.

## 2026-11-05 - Multi-monitor window, calmer stop latch, visible progress
- Window: resizable/buttons commands were resent every frame (fought the drag); now sent on change only, and the fixed view size is re-applied when the monitor scale changes.
- Stop latch: takeover distance is 60 px (was 14), and the cursor position is re-read while our own jump lands, so mixed-DPI rounding cannot read as "user moved the mouse".
- Tutorial panel: a framed status card with spinner, elapsed time, indeterminate bar and readable events; planning ends with "Plan ready: N chapters, M steps". tutor.status adds `elapsed_ms` and `last_phase`.
- Open: monitor-scale fix could not be tried here on two screens; needs a check on the user's setup.

## 2026-11-05 - Repair a stuck tutorial step from a screenshot
- When a rehearsal step cannot find its control, the run photographs the window in front (including a dialog or menu that just appeared) and asks the vision model for the next step. The prompt includes each control's real screen rectangle, and the corrected step is written back into the script.

## 2026-11-05 - Stop a rehearsal immediately
- Moving the mouse latches a stop within about a tenth of a second, including while a model call or a click is in progress. Stop sets the same latch, and model calls are abandoned instead of running to the timeout.

## 2026-11-05 - Plan an app that is already open
- Plan is enabled from the goal alone. With App to launch and Window title both empty, it uses the frontmost other window. Rehearse, Record and Produce stay off until a script exists, and say so on hover.

## 2026-11-05 - Tutorial plan: model name and no Explorer
- Plan uses the Grab text model (`settings.ocr.llm_model`) and now says which model replied. Thinking tags and a JSON object buried after an unclosed brace are accepted. A bare app name focuses that window; only a document path or a URL goes to Explorer.
- Open: Gemma may still answer in prose. The failure now quotes the start of that reply.

## 2026-11-05 - Release 0.2.13
- Version bump for the AI tutorial director. Local MSI install for hands-on testing; no GitHub release.

## 2026-11-05 - AI tutorial director
- New crate screenit-tutor (L4, pure): script model + selectors, human cursor paths, safety guard, deterministic player, LLM planner/repair prompts, rehearse, perform (per-chapter recording), produce plan (chapter cards, idle trim, zoom, callouts, captions, SRT). Traits UiTree/InputDriver/AppLauncher/LlmChat/Pace with fakes.
- platform::automation: UIA snapshot (CacheRequest, ~25 ms), SendInput driver (kill hotkey Ctrl+Shift+Pause, 14 px mouse deviation = takeover), launcher. llm: LlmChat for LM Studio.
- Engine: ui.snapshot, input.*, app.launch, tutor.{plan,script.get/set,save,load,rehearse,perform,produce,status,wait,abort}; render in tutor_render.rs. UI: AI tutorial panel (View::Tutorial), compact bar widened for the extra tile.
- Fixture: --form mode (real Win32 controls); e2e tutor_e2e plans-free rehearse/perform/produce passes on a real desktop.
- Open: produce is slow (frame-by-frame decode); no TTS narration yet; only LM Studio as brain; moving the mouse during a run aborts it by design.

## 2026-11-05 - Tutorial built by exploring, asking when stuck
- Plan now runs `tutor.explore`: the model drafts chapter goals, then picks one move at a time from the live UIA tree and a screenshot. A move is kept as a script step only if the window changed, so steps are observed, not guessed.
- After repeated misses, when the model wants to ask, or before a risky step, the run pauses and the panel shows the question: Answer (hint), I did it myself, Skip chapter, Finish here (`tutor.answer`; `question` in `tutor.status`). A partial script is kept on Finish or failure.
- Open: exploring is slow on a 4096-token context (one model call per move); untested against Word here.

## 2026-11-05 - Pointer follows the window it sees
- Explore no longer aims by a control id that goes stale when a title changes. The model points inside the picture it was just shown (0 to 1000 across that window) and the pointer moves, clicks, types or presses the key. A point that lands on a control clicks that control.
- A new title on the same window is kept and reported. A dialog is followed; when it closes, the pointer returns to the app the run started on instead of failing. A window that changes while the model is deciding is looked at again, not clicked with the old picture.

## 2026-11-05 - Faster tutorial video, a live planning bar, plan saved as JSON
- Produce reads each recording straight through and reuses a frame it already decoded. A 10 second clip no longer restarts the decoder a few hundred times.
- While Plan (or Produce) runs, an always-on-top bar shows the timer, a progress count and Stop. screenIt comes to the front when the job finishes, or when the model asks a question.
- Plan writes the script to a `.json` file (the script box, or `tutorial-<time>.json` in the output folder) and shows that path.

## 2026-11-05 - AI tutorial button label stays inside, marked alpha
- Tile labels shrink to the button instead of painting past it. The capture-bar tile carries an Alpha chip, and the tutorial screen opens with "Alpha release. Still being tested."

## 2026-11-05 - AI tutorial button fits the capture bar
- The hint under AI tutorial was wider than the tile (`Teach a task`). The compact window is sized again on the first frame, so a 125% display no longer keeps the point size as pixels and clips the last buttons.

## 2026-11-05 - AI tutorial documented
- README features and the using table list the alpha AI tutorial, with a capture-bar shot and the tutorial screen. The wiki has an English and Arabic guide (Plan, Rehearse, Record, Produce, library).

## 2026-11-05 - Tutorial recordings join the library
- Record files each chapter clip as a library video (tag `tutorial`, the app's window title). Produce files the finished movie the same way. Both show up on the next `tutor.status` or `tutor.wait`.

## 2026-11-06 - Auto-polish for any recording (FocuSee-style, phase 1)
- record/events.rs: `EventLog` + `EventSampler` (clicks with the control rect under the pointer, moves, shortcuts, typing times; typed characters are never stored). The capture loop in mf.rs polls them and writes `<clip>.events.json` (`record.start` `event_log`, default on; chip "Auto-polish" on the record bar). Mouse wheel is not logged (polling cannot see it).
- record/polish.rs: `PolishPlan` from an event log: idle cut, typing speed-up, zoom shots on click clusters, click rings, shortcut badges, smoothed/fading pointer, reframing to square/vertical/wide that follows the pointer. Audio is cut and resampled to the same timeline (`retime_audio`).
- engine/polish_render.rs: renders the plan (pointer glow/ring, badges, padding, shadow, rounded corners). `VideoReader::audio_pcm` and `VideoWriter::write_with_audio` (MF AAC) added so polished videos keep their sound.
- Commands: `video.events.get`, `video.polish.opts`, `video.polish.plan`, `video.polish` (background job; progress through `tutor.status` / `tutor.wait` / `tutor.abort`). Polish bar under a loaded video. Parity rows vid.events, vid.polish, vid.reframe. Budget `polish_1080p_frame_ms`.
- The tutor's own produce plan is unchanged (it still uses `tutor::produce::Plan`); the two share only the renderer helpers.
- Still open: wheel events, 3D tilt / motion blur, cursor styles that replace the captured pointer, polish a clip that has no event log.

## 2026-11-06 - Local speech: subtitles, silence/filler cuts, denoise, narration (FocuSee-style, phase 2)
- record/speech.rs: `SpeechToText` / `TextToSpeech` traits, `Transcript` with word times, WAV helpers (48k stereo to 16k mono, any WAV to 48k stereo), caption grouping and SRT. record/audio_fx.rs: silence ranges (RMS), filler-word ranges, mixing, RNNoise noise reduction (`nnnoiseless`, in ATTRIBUTION.md).
- llm/speech.rs: `HttpSpeech` for `/v1/audio/transcriptions` (multipart WAV, `verbose_json` word timestamps, falls back to segment text) and `/v1/audio/speech`. Settings > Speech tab (URLs, models, voice, key, timeout, Test connection). Windows voice fallback in platform/tts.rs (Windows.Media.SpeechSynthesis, offline). Fakes `FakeStt` / `FakeTts` in testkit.
- Commands: `video.transcribe` (background job, writes `clip.transcript.json` + `clip.captions.json`), `video.captions.get/set/export/burn`, `video.silence.cut`, `video.audio.denoise`, `video.narrate`; `video.polish` gained `silence`, `fillers`, `captions`, `denoise`; `tutor.produce` gained `narrate` (each caption spoken where it starts, never over the last one). These renders reuse the polish pipeline with picture effects off, so they work on any recording (no event log needed) and keep the sound.
- `PolishOpts.extra_cuts` (source ranges) and `PolishPlan.captions` carry silence/filler cuts and subtitles on the output timeline. Parity rows vid.transcribe, vid.captions, vid.silence, vid.denoise, vid.narrate.
- Speech tab and speech buttons use plain English strings (like the polish bar), not i18n keys except the tab name.
- Still open: no real speech server was available here, so the HTTP backends are tested against a fake server only; trimming/cutting existing video commands still drop audio; narration is not time-stretched to the picture.

## 2026-11-06 - Local language-model text layer (FocuSee-style, phase 3)
- tutor/text.rs: prompts and strict parsers for chapters + title, description, subtitle clean-up (same line count back), one caption per keyframe, and a zoom keep-list. Every prompt stays under about 7000 characters (transcripts are thinned evenly) so a 4096-token model can answer; replies cap at 1024 tokens.
- Commands (background jobs, result beside the video): `video.chapters.suggest`, `video.describe` (both write `clip.chapters.json`), `video.chapters.get/set` (hand edits, YouTube chapter list), `video.captions.polish` (`cleanup` keeps a batch unchanged when the model answers badly; `frames` captions keyframes of a silent recording and will not overwrite subtitles without `replace`). `video.polish` gained `llm_clicks` (the model keeps only the zooms that matter; a bad answer keeps all).
- Speech row in the video bar: Transcribe, Cut silences, Burn subtitles, Chapters, Describe, Polish text, Denoise. Parity rows vid.chapters, vid.captions.llm, vid.zoomfilter.
- Still open: the click filter sees only where a click landed (events carry no control names); no real LLM/STT server was used here, so replies are tested with canned model output; UI strings are plain English; the video bar was not screenshotted this session.

## 2026-11-06 - Tutorial screen can be maximized
- Opening AI tutorial turned the maximize button off and forced a normal window, so the form was cut off on a laptop. The tutorial view now resizes and maximizes like the editor, opens fitted to the work area, and wraps the Plan / Rehearse / Record / Produce row.

## 2026-11-09 - Search terms on the repo
- README opens by naming screenIt as a Windows screen recorder, screenshot tool, and open-source Snagit alternative. GitHub About description, website (Releases), topics, and Discussions match those searches.

## 2026-11-19 - Release 0.2.21

- Recording: explicit Start button before the countdown; toolbar placed in physical pixels on the monitor holding the area, topmost. Capture bar resizes when leaving a growable view.
- Open: Print Screen from the tray does not show the overlay on 0.2.20 (overlay drive runs but no window appears); not solved.


## 2026-11-19 - Release 0.2.26

- Recording bar: native placement and sizing (place_bar), work-area aware, draggable, collapsible. Still open: Print Screen from the tray shows no overlay.


## 2026-11-19 - Release 0.2.27

- Recording bar drag is our own (cursor delta, native SetWindowPos) instead of the OS caption drag; size uses the DPI of the monitor at the target spot and the position is clamped to its work area, so it no longer oscillates between DPIs or leaves the screen.


## 2026-11-19 - Release 0.2.28

- Polish zoom: UIA element rect was the whole window for every click, and zoom_rect refuses targets over 1/5 of the frame, so no click zoomed (one zoom from an off-region click). Element rect is used only when small and containing the click; off-region clicks are skipped. Verified on a real recording: 1 shot became 5, frame at 3.8 s is zoomed.
- Polish bar: widgets used the same fill as the bar; now contrasted, grouped, tooltips, accent Render button. docs/audio.md added.


## 2026-11-19 - Release 0.2.29

- SpeechSettings::uses_os_voice: tts_url of windows/system/built-in/os/default means the OS voice; before, the word was used as a URL and narration failed.



## 2026-11-19 - Release 0.2.30

- platform/stt.rs: SAPI dictation over a temp WAV (SpInprocRecognizer + SpStream), phrase times from the event offset, words spread by length; services.stt_fallback; SpeechSettings::uses_os_stt; test speaks with WinTts and recognizes it.
- Window: set_main_maximized (ShowWindow) replaces the egui Maximized command, which was dropped on Settings -> Library. Release builds sometimes crash rustc at link (0xc0000005); retry or -j 1.


## 2026-11-19 - Release 0.2.31

- ui-egui/speech_steps.rs: ordered step queue over existing commands, advanced from poll_polish on job end; auto-inserts transcribe when burn / filler cut lacks a transcript of the current file; intermediates deleted.
- record::speech::normalize_speech/normalize_wav (90th-percentile 20 ms RMS to ~-18 dBFS, peak and 30x caps) before SAPI.


## 2026-11-19 - Release 0.2.32

- New crate screenit-whisper (L5, platform may use it): candle 0.11 Whisper, own Slaney mel bank (matches librosa) and byte-level tokenizer decode, greedy decode with timestamp rules, seek on last full timestamp, words spread per segment. Models downloaded via WinUpdateHost (WinHTTP, follows the HF redirect) into %LOCALAPPDATA%\screenIt\models. tiny model transcribed the TTS sentence exactly in 1.2 s.
- record::speech::LocalSpeech + LocalModel; Services.stt_local; settings stt_engine/whisper_model; engine pick_stt; commands speech.models, speech.model.download.


## 2026-11-19 - Release 0.2.33

- UI: Make video panel replaces Speech row + Steps row; one video.polish call with silence/fillers/captions/denoise plus picture params; transcribe first (pending params) when needed. Removed speech_steps.rs (the ordered-steps idea; the order is fixed because it only has one sensible order).
- engine: video.polish accepts a recording with no event log when a sound edit is set (empty EventLog).


## 2026-11-30 - Release 0.2.36

- Installer finish page (WixUI_Minimal) tells the user screenIt is installed, and Finish starts it. Silent updates still use msiexec /qn and the updater relaunches the app.

## 2026-11-30 - Release 0.2.35

- Version bump for Print Screen from the tray, the region default, and copying captures to the clipboard.

## 2026-11-29 - Print Screen from the tray, region default, clipboard

- Print Screen while parked in the tray never opened the capture screen: eframe skips `ui` for a hidden window, so the overlay was never created. Ask to paint while hidden and raise the capture window if it comes up off-screen.
- A fresh install binds Print Screen to a region capture and copies the image to the clipboard. Settings > General (and the capture bar) chooses Region, Full screen or Last region; the next keypress uses it.

## 2026-11-19 - Release 0.2.34

- Library: explicit rows of floor((w+gap)/(220+gap)) cards instead of horizontal_wrapped, which stopped wrapping in the maximized window.
- poll_polish opens the rendered video via open_video_file (shared with the Library open).

## 2026-12-01 - Scrolling capture of real web pages

- Reproduced in Edge with `crates/platform/examples/scroll_probe.rs` (fixed side menu, sticky header, floating back-to-top button, rows with :hover). 0.2.37 still stacked frames for two reasons.
- Floating button: rows under it differ by 3.5%, over the 1% row limit. overlap_matches now accepts an offset when every differing row differs only inside one band narrower than 1/6 of the compared width. Wrong offsets on that table came within 1.6% by area, so an area tolerance was not safe.
- Hover: the wheel left the pointer mid-page, highlighting a different row each frame. ScreenSource::move_cursor + engine park_cursor move it beside the area (or onto its right edge) before the first grab and after each scroll.
- Fixed edge columns are drawn from the first frame and extended with its last row. The sticky footer pastes only the footer rows; it used to paste the whole last frame, which put a header copy mid-image.

## 2026-12-03 - Release 0.2.38

- Version bump so the Chrome scrolling-capture stitch and the remote-desktop startup fix (Direct3D fallback, startup log) ship in the installer.

## 2026-12-03 - Direct3D fallback renderer

- eframe gets `wgpu_no_default_features` plus `wgpu` with only `dx12` + `wgsl`. ui_egui::run tries glow, then wgpu on the same thread (eframe keeps the event loop in a thread-local, so a second run_native works); the session and setup closure sit in an Rc<RefCell<Option>> so a failure after the app was created is not retried.
- Verified on the RDP host: glow fails, wgpu picks "Microsoft Basic Render Driver" (Dx12, Cpu) and the window draws. Exe 18.1 -> 23.1 MB. `SCREENIT_RENDERER=wgpu|glow` forces one.

## 2026-12-03 - Startup failure log

- Remote PC (RDP, no GPU driver: Remote Display Adapter + Basic Display Adapter) "crashed" on start with no WER entry: eframe glow failed with "egui_glow requires opengl 2.0+" and the message went to eprintln in a windows-subsystem exe.
- apps/screenit/src/diag.rs: `<data>\logs\screenit.log` (rotated at 1 MB) always gets panics (with backtrace) and startup errors; `--log`/`--log=debug`/`SCREENIT_LOG` installs a `log` logger so eframe/winit messages and startup steps are recorded. platform::window::error_box shows the failure.

## 2026-12-01 - Scrolling capture in Chrome (menus that become sticky)

- Chrome repro (page2.html): the banner scrolls away, then the menu bar and side menu stick; a wide toast and a fixed badge float on top. 7 frames stitched to 9724 px; now 3465.
- Per frame: sticky_top crops rows pinned at the top against a non-identical neighbour (retry with k=0), and frame_span takes fixed columns from neighbour pairs over the top half only (a footer entering the menu columns broke the full-height test). The overlay band limit is n/4.
- paste_page keeps the accumulated pixels in fixed columns; new rows there continue the row above unless the frame changed since the previous frame.
- vote_overlays: where 3+ frames saw a body pixel, the majority value wins, which drops repeated fixed badges and scrollbar thumbs. Rows seen by only two frames keep the pasted value, so the second frame's badge stays.

## 2026-12-01 - Release 0.2.37

- Version bump so the scrolling-capture stitch fix ships in the installer.
- candle.exe gets the same publisher-policy opt-out as light.exe, so an older WiX install cannot make the MSI build load the wrong wix.dll.

## 2026-12-01 - Scrolling capture with a fixed side menu

- stitch_vertical only ignored a right-hand scrollbar. A side menu that stays put made every row miss, so each screenshot was pasted in full under the last one. Matching now skips columns that do not move between frames.
