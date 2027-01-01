---
level: patch
---

- A sandboxed Run whose image cannot start the `pdo` of the machine (typically a `pdo` built from source on a Linux newer than the image) now fails while its sandbox is prepared, instead of leaving its node running for ever. The Info tab names the missing glibc version, or the system or architecture mismatch, and says what to do: install a published version of `pdo`, or choose a compatible image in the staging profile, then launch a new Run.
- The "Run shell" window is exposed to screen readers as a named dialog. While it is open, the `[` and `]` keys no longer collapse the panels behind it. Opening it puts the keyboard in the shell, Tab no longer reaches the page behind it, and closing it gives the focus back to the button that opened it. With the keyboard in the shell, Escape goes to the shell: close the window with its Close button or a click outside.
- The "More actions" menu of a Run, pipeline or Trigger row gives the keyboard focus back to its button when it closes, and a window or a confirmation opened from the row gives it back to the button that opened it. Before, the next Tab started again from the top of the page.
