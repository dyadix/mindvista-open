# MindVista

**MindVista** is a powerful mind mapping plugin for JetBrains IDEs, designed to bridge the gap between high-level
project planning and low-level code implementation. By integrating visual mind maps directly into your development
environment, MindVista allows you to organize thoughts, track complex tasks, and leverage AI agents to break down and
resolve work—all without ever leaving your IDE.

## 🚀 Elevator Pitch

Stop jumping between your browser, specialized planning tools, and your IDE. MindVista brings your project's roadmap
directly to where you work. Create hierarchical plans, attach them to your code, and use AI to turn those plans into
reality. It’s the visual missing link in your development workflow.

## ✨ Features

- **Native IDE Editor:** A fully interactive, auto-layout mind map editor that lives inside IntelliJ IDEA and other
  JetBrains IDEs.
- **AI Agent Integration:** Seamlessly launch AI agents (like JetBrains **Junie**) directly from any task node. The
  agent receives the full context of your map and project to help you implement features or fix bugs.
- **Hierarchical Task Management:** Structure your thoughts using specialized node types: `Goal`, `Project`, `Task`,
  `Requirement`, `Note`, and `Data`.
- **Status Tracking:** Track progress visually with statuses like `InProgress`, `Critical`, `Ready`, and `Resolved`.
- **Live Code Links:** Attach `file:` links to nodes to navigate directly to relevant source code or documentation.
- **Keyboard-First Workflow:** Fast navigation and editing with a rich set of mnemonic keyboard shortcuts.
- **Version Control Friendly:** Maps are stored as clean, human-readable `.mvst` (JSON) files that are easy to diff and
  review in your git history.

## 🏁 Quick Start

1. **Install:** Search for **MindVista** in the JetBrains Marketplace (`Settings | Plugins`) and install it.
2. **Create a Map:** Right-click a directory in the Project view and select **New | MindMap** to create a `.mvst` file.
3. **Build your Plan:**
    - `Tab`: Add a child node.
    - `Enter`: Edit the selected node.
    - `Space`: Collapse or expand subtrees.
    - `T`: Cycle through node types.
4. **Leverage AI:** Right-click any node and select **Resolve with AI** (or press `Ctrl+R`) to let an AI agent
   handle the implementation.

## 💬 Community & Feedback

**GitHub Discussions** is a primary channel for feedback, questions, and feature ideas. It's the best place to:

- Ask questions about how to use MindVista.
- Share your mind maps and workflows.
- Suggest new features or improvements.
- Connect with other users.

👉 **[Join the MindVista Discussions](https://github.com/dyadix/mindvista-open/discussions)**

## 📚 Documentation

Detailed guides are available in the `doc/` directory:

- [Introduction to MindVista](doc/introduction.md)
- [Keyboard Shortcuts Cheatsheet](doc/keyboard-shortcuts.md)
- [Configuring AI Agents](doc/configuring-ai-agent.md)

## 🔗 Links

- [JetBrains Marketplace](https://plugins.jetbrains.com/plugin/32397-mindvista/edit)
- [GitHub Discussions](https://github.com/dyadix/mindvista-open/discussions)
- [Issue Tracker](https://github.com/dyadix/mindvista/issues)
