---
level: patch
---

- On the Review page, a comment being typed is no longer lost when the text of the file arrives or
  when you click "Reload": the box stays open with its whole text, the caret and the keyboard, and
  so does a draft being edited. When its line is no longer in the diff, the box moves to the top of
  the file and stays in view; when its file or the whole comparison is gone, the text is kept as a
  draft, the page says so, and the rest of the sentence triggers none of its shortcuts.
- A comment unfolded by hand stays unfolded when the diff is reloaded.
- During "Reload" the diff stays on screen instead of "Loading diff...", and a reload that fails
  leaves it there.
- While the text of a file loads, every line of its diff shows its own text: from the second hunk
  on, each number showed the text of a later line.
