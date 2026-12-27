# Local settings helper protocol (v3)

The host starts `kotoha-settings[.exe]` with argument `--host`. The host writes
a complete snapshot immediately, even before the child reports `ready`. Subsequent
snapshots follow updates and commands. UTF-8 TSV, LF, no escaping. Replace TAB,
CR, LF in text fields with spaces. Empty fields kept. Flush after each command
or snapshot. No filesystem IPC, no sockets.

Host stdin of child (fields separated by TAB, not spaces):

    state   platform   lang_pref   lang   theme_pref   icon   badge   hint   login   tone   message
    source  id   name   language   badge   canonical   label   active   problem
    source  ...
    end

- `platform`: `macos` or `windows`
- `lang_pref`: `auto`, `zh-Hans`, `en`, or `ja`
- `lang`: resolved active UI language (`zh-Hans`, `en`, or `ja`)
- `theme_pref`: `auto` (follow system), `light`, or `dark`
- `icon`, `badge`, `hint`: `1` or `0` (`-` on Windows)
- `login`: `0`, `1`, or `2` (requires approval; `-` on Windows)
- `tone`: `ok`, `info`, `warning`, `error`, or empty
- `message`: localized status text or empty
- `canonical`: `Shift+Win+E` etc. per Rust core; `label`: `⇧⌘E` or `Ctrl+Alt+Shift+E`; both empty if unbound
- `active`: `1` or `0`
- `problem`: blank, or short localized status (e.g. `Waiting for Kawa` / `Unregistered`)

Host may also send a single-line `focus` command to bring the window forward.
After a switch, the Windows host sends a single line `active<TAB>id` with
the observed layout of the target thread. Only the active indicators change.
Closing the pipe causes the child to exit.

Child stdout to host commands (one line each, fields TAB separated):

    ready
    record    id
    cancel
    set       id    canonical
    set-mac   id    keyCode    modifierFlags
    clear     id
    select    id
    refresh
    lang      auto|zh-Hans|en|ja
    theme     auto|light|dark
    icon      1|0
    badge     1|0
    hint      1|0
    login     1|0|2
    quit

Ignore unknown commands. `ready` = UI appeared. `record` pauses host hotkeys,
`cancel` resumes. `set-mac` carries decimal NSEvent key codes and modifier flags to
the macOS host for physical key mapping. `set`, `set-mac` and `clear` end recording and resume hotkeys even on
failure; save immediately if valid, report rejected commands via `tone=error`.
`lang` updates the persisted language preference and triggers a fresh localized
snapshot immediately. `theme` updates the persisted appearance preference (`auto`,
`light`, or `dark`) and triggers a fresh snapshot. `badge` toggles the active
input-source badge next to the macOS status bar icon. `login 2` opens macOS Login
Items settings. `quit` exits the whole app; closing the GPUI window exits only
the helper.
