# Configuring the AI Agent

MindVista does not talk to a language model directly. Instead, when you
ask it to *Resolve* a `Task` node, it writes a Markdown instructions
file to a temporary location and hands the path to an **external AI
coding agent**. Which agent is invoked is a per‑project setting.

## Opening the settings page

Go to **Settings | Tools | MindVista**. The page contains a single
control:

- **Resolve with Tool** — a drop‑down listing every AI agent MindVista
  can invoke on the current project. The first entry is always
  *Junie*; the remaining entries mirror the tools you have registered
  under *Settings | Tools | External Tools*.

The value is a project‑level setting. It is persisted in
`.idea/mindvista.xml`, so it is part of the project configuration.

The default is **Junie**. If the
stored id refers to a tool that no longer exists, MindVista
silently falls back to the default.

## Option 1: JetBrains Junie (default)

You need to install Junie CLI first as describedd [here](https://junie.jetbrains.com/).

When *Resolve with Tool* is set to **Junie**:

1. MindVista generates the instructions file for the target node.
2. It opens a tab with the task name in the built‑in IDE
   *Terminal* tool window, using the project's base directory as the
   working directory.
3. Internally it runs the command

   ```
   junie -p <project-path> "Follow the instructions in the file: <instructions-path>"
   ```

   The executable is `junie` on Linux/macOS and `junie.bat` on Windows;
   values are quoted using shell‑appropriate rules.
4. Junie reads the instructions file and works on the project.
   When it is finished, it flips the node's status to `Resolved` in
   the mind map file, exactly as the instructions request.

No additional MindVista configuration is required — you only need to
make sure the `junie` executable is on your `PATH` (or in a location
your shell picks up when the IDE launches it).

## Option 2: Any external CLI tool

Any command‑line AI coding agent can be plugged in by registering it
as an ordinary IntelliJ *External Tool*. MindVista then invokes that
tool in the built-in terminal, with one addition: it exposes the generated
prompt as the `$ai_prompt$` macro so the tool can consume it.

### Step 1 — Register the CLI as an External Tool

1. Open **Settings | Tools | External Tools** and click **+** to add a
   new entry.
2. Fill in the fields:
    - **Name** — displayed in the *Resolve with Tool* combo and used
      as the fallback identifier when MindVista looks the tool up.
      Pick a short, human‑readable name (for example, `Claude`).
    - **Program** — the path to (or name of) the CLI executable.
    - **Arguments** — any flags the CLI needs, ending with the
      `$ai_prompt$` macro so the generated MindVista instructions are
      passed to the agent (see [The `$ai_prompt$` macro](#the-ai_prompt-macro)
      below).
    - **Working directory** — usually `$ProjectFileDir$` so the agent
      operates on the current project.
3. Click **OK**.

### Step 2 — Select it in MindVista

Open **Settings | Tools | MindVista**, pick the new entry in the
*Resolve with Tool* combo, and apply.

From now on, every *Resolve with _Tool_* action on a task node
will:

1. Generate the instructions file.
2. Look up the selected external tool (by its action id, then by name,
   then by display name).
3. Launch it in IntelliJ's built-in terminal. IntelliJ substitutes `$ai_prompt$`
   with that value inside *Program*, *Arguments*.

If the selected tool cannot be found at run time (for example, because
it was deleted), MindVista logs a warning and does nothing. The node
is left untouched — re‑select an existing tool in the settings page
and try again.
    
## The `$ai_prompt$` macro

MindVista registers a macro named `ai_prompt` (implemented by
`AiPromptMacro`). Because IntelliJ macro variables are referenced with
surrounding `$` signs, you use it in External Tool fields as:

```
$ai_prompt$
```

When the tool is launched by MindVista as the *Resolve with AI* agent,
`$ai_prompt$` is expanded to a short instruction line pointing at the
temporary file that MindVista just wrote, for example:

```
Follow the instructions in the file: /tmp/mindvista-instructions-1234567890.md
```

The instructions file itself is a normal Markdown document. It
contains the plugin's standard preamble, the "Main Goal" checklist
(including the request to set the node's status to *InProgress* at
the start and *Resolved* on success), the path to the source
`.mvst` mindmap file, a description of the target node with its
context (title, type, link, status, ancestor chain), and a listing
of any child nodes.

### What the tool actually receives

The macro expands to a *sentence*, not to the raw file path. Most CLI
agents accept a natural‑language prompt as their positional argument
and can happily follow `Follow the instructions in the file: …` on
their own — they will open the file, read it, and act on it. If your
CLI expects an argument shape that is different (for example, a flag
that names a prompt file), you have two options:

- Pass `$ai_prompt$` as the last argument anyway and let the agent
  parse the sentence — this is what MindVista does with Junie.
- Wrap the CLI in a small shell script that extracts the path from
  the sentence and re‑invokes the CLI with the shape it expects, and
  register that script as the External Tool.

## Example: configuring the Antigravity CLI

Assuming you have the Antigravity CLI
installed and available on your `PATH` as `agy`, a working
configuration looks like this.

**Settings | Tools | External Tools → +**

| Field              | Value              |
|--------------------|--------------------|
| Name               | `Antigravity`      |
| Program            | `agy`              |
| Arguments          | `--add-dir $ProjectFileDir$ --add-dir /tmp -p "$ai_prompt$"` |
| Working directory  | `$ProjectFileDir$` |

Notes:
* The `-add-dir` options allow Antigravity to access the project as well as the instructions file.
* The `-p` option specifies the prompt (print) mode.
* The prompt is enclosed in double quotes as a single parameter.

Click **OK** to save the tool.

**Settings | Tools | MindVista**

- Set *Resolve with Tool* to **Antigravity** and apply.

Now, right‑clicking a `Task` node and choosing *Resolve with 'Claude'*
will:

1. Write `/tmp/mindvista-instructions-<random>.md` with the node
   description.
2. Launch `agy "Follow the instructions in the file: /tmp/mindvista-instructions-<random>.md"`
   with the project directory as the working directory.
3. Let Antigravity read the instructions file and modify the project
   accordingly, including marking the task as `Resolved` in the
   `.mvst` mindmap file.

The same recipe works for other CLI agents (for example, `claude`, `codex`,
`aider`, or your own script) — only the *Program* value
and possibly the argument style change.
