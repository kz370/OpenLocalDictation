# API Reference — Tauri IPC (Open Local Dictation v0.2.0)

Frontend wrappers live in `src/ipc.ts` (`ipc.*` for commands, `on()` for events). Every command that
can fail returns `Result<T, AppError>`; errors reach the UI as `{ code, detail }` (see §4).
There are **29 commands**.

## 1. Commands

### Settings and app
| Command | Args | Returns | Notes |
|---|---|---|---|
| `get_settings` | — | `Settings` | |
| `color_profiles` | — | `ProfileInfo[]` | The color profiles (`id`, `label`, `accentLight`, `inkLight`, `accentDark`, `inkDark`, `tint`); the pages build their accent variables and the recolored app icon from it. |
| `save_settings` | `settings: Settings` | `Settings` | Sanitizes and saves. Starts or stops the taskbar button when `taskbarWidget` changed; keeps `taskbarWidgetX` (owned by dragging). `languageModels` (model per language) and `mixLanguages` are saved as sent and take effect on the next take; a change of either preloads models. Re-applies the overlay layout when `overlayLayouts` or `overlayHorizontalOnly` changed. Keeps `overlayX/Y`, `overlayPinned`, `overlayMini`, `overlayMiniWidth` and `modelsDir` (owned by dragging, the overlay commands and `models_set_dir`). Unloads the recognizer when `model` or `device` changed, re-registers the hotkey when `shortcut` changed, updates the autostart entry when `startWithOs` changed. Emits `settings://changed` and `gpu://changed`. |
| `shortcut_errors` | — | `string[]` | Registration failures from the last `register_all`. |
| `shortcuts_capture` | `capturing: bool`, `reviewShortcuts?: bool` | `()` | `true` releases all global shortcuts (settings is recording a new one) or, with `reviewShortcuts`, swaps in the review keys; `false` re-registers the normal ones. |
| `app_info` | — | `AppInfo` | version, paths, NVIDIA info, current and default models folder. |
| `open_logs` | — | `()` | Opens the logs folder in Explorer. |
| `mic_status` | none | `"ok" \| "muted" \| "missing" \| "blocked"` | The microphone's usability right now (`mic::check`). The overlay asks once when it opens, then follows `mic://status`. |
| `mic_test_start` | none | `()` | Opens the chosen microphone and emits `mic://level` `{value, bands}` (about 20 per second) until `mic_test_stop`. Only levels are sent; audio is dropped at once. Refused while dictating. Used by the Home page's Test microphone. |
| `mic_test_stop` | none | `()` | Stops the microphone test (idempotent). |
| `audio_inputs` | — | `AudioDevice[]` | Real microphones only; loopback devices (Stereo Mix, virtual cables) are excluded. |
| `settings_minimize` | — | `()` | Title-bar button of the frameless settings window. |
| `settings_toggle_maximize` | — | `bool` | Title-bar button: maximizes the settings window or restores it; returns whether it is maximized now. |
| `settings_is_maximized` | — | `bool` | Whether the settings window is maximized (the button's icon). |
| `settings_close` | — | `()` | Re-registers shortcuts and hides the settings window (app keeps running in the tray). |
| `app_restart` | — | `()` | Starts the installed exe with `--delay 1500` and quits this process (GPU/CPU switch). |

### Speech models
| Command | Args | Returns | Notes |
|---|---|---|---|
| `stt_loaded` | — | `LoadedModel[]` | The speech models in memory (`kind`, `device` "gpu"/"cpu", `gpuBlocked` when the GPU is on but the model's `.ort` format cannot use it, `language` "" = detects). Empty until start-up preloading or a take has loaded one. Polled by Settings every 1.5 s. |
| `stt_load` | `id` | `()` | Loads one model into memory now (Settings > Load, after a confirmation dialog); resolves when loaded, emits `models://changed`. |
| `stt_unload` | `id` | `()` | Frees a loaded model's memory (Settings > Unload, after a confirmation dialog). Files are never touched. |
| `models_add_own` | `dir` | `ModelEntry` | Adds a model folder the user picked ("Add your own model"): validated with `engine::detect`, stored in `Settings.userModels`, linked in place (never copied or deleted). Error `invalid` with the reason when the folder is not a supported model. |
| `models_list` | — | `ModelEntry[]` | The six catalog models (four Whisper, Moonshine base Arabic, NVIDIA Parakeet TDT 0.6B v3; `kind` says which), then every other model folder found in the models folder (`custom: true`, id `custom:<path>`). |
| `models_download` | `ids: string[]` | `()` | Queues catalog models; progress on `models://download`. Only called after the user pressed Download. |
| `models_cancel` | `id: string` | `()` | |
| `models_set_dir` | `dir?: string` | `string` | Existing absolute folder, or empty for the app's own folder. Refused during a download or recording. Unloads the recognizer, resets `model`, saves `modelsDir`. Nothing is moved or copied. Returns the folder now in use. |

There is **no** command that deletes a model.

### GPU / CPU
| Command | Args | Returns | Notes |
|---|---|---|---|
| `gpu_status` | — | `GpuStatus` | |
| `gpu_set_enabled` | `enabled: bool` | `()` | Sets `device` to `gpu`/`cpu`, unloads the recognizer. Effective after a restart. |
| `gpu_install` | — | `()` | NVIDIA only. If Open Local Assistant's pack exists it is linked (hard link, copy fallback) and the call returns when done; otherwise the pack downloads in the background with progress on `gpu://download`. On success `device` becomes `gpu`. |
| `gpu_cancel` | — | `()` | Cancels a running pack download. |

There is **no** command that removes the CUDA libraries.

### Dictation overlay
| Command | Args | Returns | Notes |
|---|---|---|---|
| `dictation_cancel` | — | `()` | Esc / X: discards review, drops recorded audio, sets the cancel flag, hides the overlay. |
| `dictation_insert_now` | `text: string` | `()` | Stops listening. With review on and some text heard, opens the editor first (`dictation://state` `reviewing`); with no text no editor opens. An empty final transcript closes any editor opened that way and shows `empty`. |
| `dictation_confirm` | `text: string` | `()` | Inserts the edited text: shrinks the overlay, restores focus to the target window, waits 150 ms, types/pastes. |
| `dictation_retry` | — | `()` | Throws the take away (retracting live-typed text) and listens again. |
| `dictation_set_language` | `language: string` | `()` | Saves `language` ("auto", "mix" or a code); emits `settings://changed`. |
| `dictation_reset_overlay_position` | — | `()` | Clears `overlayX/Y` and moves the overlay to its default spot. |
| `settings_open` | — | `()` | Opens the settings window (the overlay's gear button). |
| `overlay_set_orb_shift` | `shift: i32` | `()` | Bubble style: saves where the mic circle sits relative to the window center (logical px) when a drag ends; emits `settings://changed`. Reset by `dictation_reset_overlay_position`. |
| `overlay_set_pinned` | `pinned: bool` | `()` | Also the idle overlay's X button (unpin = close the window, never quits the app). Saves `overlayPinned`, emits `settings://changed`. Pinned: the overlay shows now and stays on screen (always on top), falling back to an idle card after each dictation (event `overlay://idle`). Unpinned and idle: hides. |
| `overlay_set_mini` | `mini: bool` | `()` | Saves `overlayMini`, emits `settings://changed`, re-applies the small (400x68) or full (480x176) layout. Review stays small: its editor floats above the pill. |
| `dictation_toggle` | — | `()` | Overlay mic button: starts dictation, or stops and inserts when listening. |
| `overlay_resize` | `width: u32, commit: bool` | `()` | Small overlay width in logical px (clamped 320-800). Applies to the window live; `commit` saves `overlayMiniWidth` and emits `settings://changed`. Ignored while `overlaySizeLocked`. |
| `overlay_fit_width` | `width: u32` | `()` | Grows the small overlay to the header width the page measured (logical px, clamped 320-800) and saves `overlayMiniWidth` (emits `settings://changed`). Never shrinks; applies even while `overlaySizeLocked`. |
| `dictation_overlay_card` | `shapes: [x,y,w,h][]?` | `()` | Small layout only: cuts the card's part of the window region to these fully rounded shapes (logical rects in the window: the bubble style's circle and, while shown, its pill), or lets the card fill its box again (`null`). |
| `dictation_overlay_bubble` | `bubble: [x,y,w,h]?` | `()` | Adds the small overlay's bubble (live text or review editor) to the window's visible region, kept apart from the language-menu rectangle, or removes it. |
| `overlay_hide_idle` | - | `()` | Hides the overlay if nothing is being dictated: the hover pill opened by the taskbar button, once the pointer has left both. |
| `taskbar_widget_status` | - | `TaskbarStatus` | Whether the taskbar button is on the taskbar and, if not, why (Settings line). |
| `taskbar_set_languages` | `items: { code, label }[]` | `()` | The languages the taskbar button's right-click menu lists. Sent by the overlay page whenever its language options change. |
| `taskbar_widget_reset_position` | - | `()` | Forgets the taskbar button's position (`taskbarWidgetX` = null): it returns to the default spot beside the notification area, which is saved as its position again. Emits `settings://changed`. |
| `dictation_overlay_menu` | `menu?: [x,y,w,h]` | `()` | Adds the open language menu to the overlay window region (or removes it). |

## 2. Events (backend → UI)

| Event | Payload | Target | Meaning |
|---|---|---|---|
| `dictation://state` | `DictationStateEvent` | all | `listening`, `transcribing`, `idle`, `reviewing` (editor open, still transcribing), `review` (result ready), `inserted`, `empty`, `cancelled`, `error`. |
| `dictation://target` | `{ targetApp }` | all | Friendly name of the window text will go into. |
| `dictation://review-shortcut` | `"insert" \| "retry" \| "cancel"` | overlay | Review keys pressed while another app has focus. |
| `overlay://shown` | `()` | overlay | The overlay window was just shown from hidden (or a pending zoom-out was cancelled); the page reveals the card with its pop-in zoom. |
| `overlay://anchor` | `{ x, y }` or `null` | overlay | Sent before each show: the taskbar button's center in the overlay window (logical px) while the pill is anchored to it (the page draws no circle, forces the small bubble layout and pops the pill out of that point), or `null` when not anchored. |
| `overlay://widget-hover` | `bool` | overlay | The pointer rested on the taskbar button (`true`, after 300 ms) or left it (`false`). |
| `overlay://tray-open` | `bool` | overlay | The tray opened the pill above the taskbar button and it stays open without a hover (`true`), or another window came to the front and it may go (`false`). |
| `mic://status` | `"ok" | "muted" | "missing" | "blocked"` | all | The microphone's usability changed (checked every 2 s by `lib::start_mic_watch`); the tray icon and the taskbar button are red unless `ok`, and the overlay's idle pill says what is wrong instead of "Ready". |
| `taskbar://status` | `TaskbarStatus` | all | The taskbar button was placed, lost its taskbar (Explorer restart) or cannot be placed. |
| `overlay://hiding` | `()` | overlay | A close was requested: the page plays a 180 ms zoom-out. The window hides after `CLOSE_ANIM_MS` (210 ms) unless it is shown again meanwhile. |
| `overlay://hidden` | `()` | overlay | The overlay is about to hide: the page resets to a bare idle card and turns invisible until the next `overlay://shown`. |
| `voice://event` | `VoiceEvent` | overlay | Only `level` (value + 24 spectrum bands) and `partial` (live text). |
| `settings://changed` | `Settings` | all | |
| `settings://maximized` | `bool` | settings | The settings window was resized: whether it is maximized (Maximize or Restore icon on the title bar). |
| `models://changed` | — | all | Re-read `models_list`. |
| `models://download` | `DownloadProgress` | all | |
| `gpu://changed` | — | all | Re-read `gpu_status`. |
| `gpu://download` | `GpuProgress` | all | |

## 3. Types
See `data_models.txt` for every payload shape.

## 4. Error codes
`stt_unavailable`, `mic_missing`, `mic_muted`, `mic_blocked` (no usable microphone: dictation does not start, the overlay shows the warning), `audio`, `download`, `invalid`, `io`, `cancelled`, `other`. The UI maps each to a
message saying what happened and how to fix it (`src/strings.ts`, `ERRORS`); `detail` is shown under
"Technical details".

## 5. Command-line arguments
| Arg | Meaning |
|---|---|
| `--delay <ms>` | Sleep before starting (max 10 s), so a restart waits for the old process to release the single-instance lock. |
| `--minimized` | Passed by the Windows autostart entry; the app has no main window so it changes nothing. |
