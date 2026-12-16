# Create / Edit preview protocol (core <-> UI)

The contract for `src/preview.rs`. Change it only together with this file.

## Flow

1. The UI (or any client) calls `desktop.create_wallpaper` or
   `desktop.edit_wallpaper`. The call stays pending until the outcome.
2. The core stages the item, starts an ordinary (never desktop) 960x540 player
   window, and once it has loaded writes one line to the UI's stdin:

   `WM LIBRARY_PREVIEW {"session","folder","title","author","description","website","hwnd","gif_capture","source_folder"}`

   - `folder`: where the item will be if accepted. For Create it does not exist yet.
   - `hwnd`: the player window, for the UI to mirror.
   - `source_folder`: string or null. When a string, accepting copies that whole
     directory into the library, and the decision needs `"project_confirmed":true`.
3. The UI decides with `commands.automation_command`, two arguments:
   `library-preview` and

   `{"session","action":"accept"|"cancel","title","author","description","website","project_confirmed"}`

   Accept limits: title and author 100 characters, description 5000. The answer
   only acknowledges the decision.
4. The core ends every session, however it ends, with

   `WM LIBRARY_PREVIEW_CLOSED {"session","success","error"}`

   and then answers the pending call (`is_success`, and `error` unless the user
   cancelled).

A running UI also gets `LM SHOWBUSY` when the session starts (and again before the
dialog line, for a UI started late) and `LM HIDEBUSY` just before the closed line.
The busy state must not block the preview dialog.

## Errors of the decision call

| Status | When |
|---|---|
| `NotFound` | no session, or another session's token |
| `FailedPrecondition` | accept before the dialog was sent, or a project copy not confirmed |
| `InvalidArgument` | not two arguments, bad JSON, unknown action, a field too long |

A second Create/Edit while one is open gets `ResourceExhausted`.

## Guarantees

- Nothing appears in the library before an accept and a successful capture.
- Cancel, a failed capture or player, the exit or restart of the UI process, a
  dropped client call, core shutdown and timeouts all remove the staging
  directory. Timeouts: preparing and loading 60 s, the unanswered dialog
  10 min, capture 2 min, copying after capture 30 min.
- Staging left by a killed core is removed at the next start.
- Edit closes a running copy of the item first and does not restore it
  (upstream does the same). A failed publication leaves the item as it was.
- Edit of an item stored with an absolute path copies the source into the item
  and stores it relative, as upstream does.
