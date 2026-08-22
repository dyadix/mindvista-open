# Introduction: What MindVista Is and Typical Use Cases

## What is MindVista?

**MindVista** is a mind‑mapping plugin for JetBrains IDEs (IntelliJ Platform)
that lives next to your source code and is tightly integrated with an AI
coding agent.

Instead of drawing diagrams in a separate application, you edit mind maps
directly in the IDE. Maps are stored as human‑readable JSON files with the
`.mvst` extension, so they can be committed to version control and reviewed
alongside code changes.

MindVista distinguishes itself from ordinary mind‑mapping tools by two key
ideas:

- **Nodes have a type and a status.** A node is not just a bubble with text:
  it can be marked as a `Task`, `Goal`, `Project`, `Note`, `Data`, or plain
  `Default`, and can carry a status such as `Normal`, `Critical`,
  `InProgress`, or `Resolved`. The editor renders each combination with
  distinct icons and colors so you can see the state of a plan at a glance.
- **Tasks can be resolved by an AI agent.** Any `Task` node can be handed off
  to an AI assistant — by default JetBrains **Junie**, or any external CLI
  tool configured under *Settings | Tools | MindVista*. MindVista generates
  a Markdown instruction file for the target task and asks the agent to
  perform the required actions on the project, then mark the task as
  *Resolved*.

## Key features

- **`.mvst` file format** — a small JSON document (`version`, `root`,
  `children`) that is diff‑friendly and easy to read outside the IDE.
- **In‑IDE editor** — pan, scroll, select, expand/collapse subtrees, add
  and reorder children, and edit titles inline.
- **Automatic layout** — node coordinates are computed on every load, so
  maps stay tidy without you having to place nodes by hand (and there is
  nothing layout‑related in the file to create noisy diffs).
- **Node links** — every node can carry a `file:` link to a project file
  (relative to the map) or an external URL; the IDE opens files in the
  editor and URLs in the browser.
- **AI agent integration** — resolve a task with a right‑click. The
  `%ai_prompt%` macro is exposed as an *External Tool* variable so custom
  CLI agents can be plugged in.

## Typical use cases

MindVista is designed to sit between "planning" and "doing". The
following scenarios are the most common reasons to reach for it.

### 1. Break a feature down into actionable tasks

Create a `Goal` at the root, decompose it into `Project` and `Task`
children, and use statuses (`InProgress`, `Resolved`, `Critical`) to
track progress without leaving the IDE. Because the map lives in the
repository, the whole team sees the same picture in code review.

### 2. Delegate implementation work to an AI agent

For each `Task` node, right‑click and choose *Resolve with 'Junie'* (or
your configured external tool). MindVista writes an instructions file
containing the task's title and context, hands it to the agent, and the
agent works on the project. When the task is finished it flips to
`Resolved` in the map.

Good candidates for this workflow are:

- Small, well‑scoped refactorings ("extract helper", "rename API").
- Repetitive bug fixes described as a checklist of tasks.
- Documentation generation, where each `Task` produces one Markdown file
  and links to it (as this very file demonstrates).
- Exploratory spikes, where a `Task` asks the agent to investigate a
  question and attach a `Note` with the findings.

### 3. Design and architecture sketches

Use `Note` and `Data` nodes to jot down decisions, constraints, and
open questions. Attach `file:` links to the actual sources they refer
to so the map becomes a live index into the codebase.

### 4. Reading and onboarding notes

While exploring an unfamiliar project, build a map that mirrors the
structure you discover, with links from nodes to the relevant files.
The map becomes a shareable "map of the territory" for teammates who
join later.

### 5. Roadmaps and personal planning

Keep a top‑level `Goal` with quarterly `Project` children, refine them
into `Task` nodes, and let the AI agent handle the mechanical parts as
priorities become clear.

