# MindVista Keyboard Shortcuts

This cheatsheet lists every keyboard shortcut supported by the MindVista
editor. Shortcuts are bare-letter mnemonics or key combinations that are
handled locally by the map component and its inline widgets; they do not
appear in the standard IntelliJ *Keymap* settings and cannot be remapped
from there.

On macOS, wherever `Ctrl` is shown for the *Find* shortcut you may use
`Cmd` instead (the plugin uses the platform "menu shortcut" modifier).

Also on macOS the map's `Ctrl`-based *action* shortcuts — *Move Up*, *Move
Down*, *Resolve*, *Break down* and *Prompt* — are remapped to `Option` (Alt)
to avoid clashing with system `Ctrl` gestures. Wherever these shortcuts are
shown as `Ctrl+…` below, use `Option+…` on macOS:

| Other platforms | macOS      |
|-----------------|------------|
| `Ctrl+↑`        | `Option+↑` |
| `Ctrl+↓`        | `Option+↓` |
| `Ctrl+R`        | `Option+R` |
| `Ctrl+B`        | `Option+B` |
| `Ctrl+P`        | `Option+P` |

All other combinations use the literal `Ctrl` key on every platform.

## Navigation (map has focus)

| Shortcut  | Action                                     |
|-----------|--------------------------------------------|
| `Shift+↑` | Select previous sibling of the current node |
| `Shift+↓` | Select next sibling of the current node    |
| `Shift+←` | Select parent of the current node          |
| `Shift+→` | Select first child of the current node     |

## Creating and editing nodes

| Shortcut        | Action                                                                       |
|-----------------|------------------------------------------------------------------------------|
| `Tab`             | Insert a new child under the selected node                                   |
| `Ctrl+Enter`  | Insert a new sibling next to the selected node (same type and level)         |
| `Enter`       | Start editing the title of the selected node in place                        |
| `Delete`      | Delete the selected node and its subtree (asks for confirmation)             |
| `Backspace`   | Same as `Delete`                                                             |
| `Space`       | Collapse / expand the children of the selected node                          |

### Inside the inline title editor

| Shortcut | Action                                                       |
|----------|--------------------------------------------------------------|
| `Enter`  | Finish editing and save the new title                        |
| `Escape` | Cancel editing and restore the previous title                |

## Moving nodes

| Shortcut  | Action                                                                                   |
|-----------|------------------------------------------------------------------------------------------|
| `Ctrl+↑`  | Move the selected node one position up among its siblings (`Option+↑` on macOS)          |
| `Ctrl+↓`  | Move the selected node one position down among its siblings (`Option+↓` on macOS)        |
| `Escape`  | Cancel an in-progress reparent drag (when dragging a node to a new parent with the mouse) |

## Changing node status

Bare-letter mnemonics that set the status of the selected node. They are
inert while any inline editor has focus.

| Key | Status        |
|-----|---------------|
| `N` | `Normal`      |
| `C` | `Critical`    |
| `P` | `InProgress`  |
| `R` | `Ready`       |
| `S` | `Resolved`    |

## Changing node type

Bare-letter mnemonic that cycles through all available node types for the selected
node. Inert while any inline editor has focus.

| Key | Action                                                               |
|-----|----------------------------------------------------------------------|
| `T` | Cycle through node types (Default, Project, Task, Goal, Requirement, Note, Data). Shows a transient tooltip with the new type name. |

## AI agent

| Shortcut  | Action                                                                                 |
|-----------|----------------------------------------------------------------------------------------|
| `Ctrl+R`  | *Resolve with `<Tool>`* — hand the selected task to the configured AI agent            |
| `Ctrl+B`  | *Break down with `<Tool>`* — ask the AI agent to split the selected task into subtasks |
| `Ctrl+P`  | *Prompt `<Tool>`…* — send a custom prompt for the selected node to the AI agent         |

On macOS these use `Option` instead of `Ctrl` (`Option+R`, `Option+B`,
`Option+P`).

> Note: bare `R` sets the status to `Ready` and bare `P` sets the status to
> `InProgress`; only the modified `Ctrl+R` / `Ctrl+P` (`Option+R` / `Option+P`
> on macOS) trigger the AI agent.

## View

| Shortcut     | Action                                                              |
|--------------|---------------------------------------------------------------------|
| `+`          | Zoom in (also `Shift+=` on layouts where `+` requires Shift, and numpad `+`) |
| `-`          | Zoom out (also numpad `-`)                                          |
| `H`          | Toggle visibility of `Resolved` nodes (same as the toolbar toggle)  |

## Search

The find bar appears under the toolbar when `Ctrl+F` is pressed anywhere
inside the mind map editor.

| Shortcut            | Action                                     |
|---------------------|--------------------------------------------|
| `Ctrl+F` / `Cmd+F`  | Show the search bar and focus its text field |

### While the search bar has focus

| Shortcut       | Action                                     |
|----------------|--------------------------------------------|
| `Enter`        | Jump to the next match                     |
| `Shift+Enter`  | Jump to the previous match                 |
| `Escape`       | Close the search bar and return focus to the map |
