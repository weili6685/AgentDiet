name: Bug Report
description: Report a bug, false-positive process lock, or unsupported AI agent path
title: "[Bug]: "
labels: ["bug"]
body:
  - type: textarea
    id: description
    attributes:
      label: What happened?
      description: Please describe the issue clearly. Do NOT paste private chat transcripts or API keys.
    validations:
      required: true
  - type: input
    id: version
    attributes:
      label: AgentDiet Version & OS
      placeholder: "e.g., v0.5.0 / macOS 15.3 Apple Silicon (or Ubuntu 24.04)"
    validations:
      required: true
  - type: textarea
    id: steps
    attributes:
      label: Steps to Reproduce / Command Output
      placeholder: "e.g., agentdiet audit / agentdiet compact codex ..."
