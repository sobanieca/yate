# Architecture Decision Records

Each file records one decision of the project: what forced it, the decision, and what follows from it.

- **A file name is a short slug of the decision.** There is no number.
- **The format is Context, Decision, Consequences.** There is no status field.
- **Presence means accepted.** The folder says what the code does now. When a decision changes,
  rewrite its ADR. When it is dropped, delete it.

| ADR                                | Decision                                                      |
| ---------------------------------- | ------------------------------------------------------------- |
| [android-build](android-build.md)  | Android gets a binary of its own, built with the Android NDK  |
| [macos-runners](macos-runners.md)  | The macOS x64 binary is built on an Intel runner              |
