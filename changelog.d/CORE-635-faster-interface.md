---
level: patch
---

- The interface starts faster: the page loads the list of Runs first (462 KB of compressed code instead of 1,492), then the canvas, the terminal, Settings, Stats and the other views in the background. On a slow link and processor, the page is usable in about a third of the time it took.
- A burst of events re-renders only what changed: typing, scrolling and opening a Run stay fluid on an instance with many active Runs.
- A visit after the first downloads nothing that did not change: the page, the shared modules and the bundles of the extensions are checked with an ETag. A file of the interface that no longer exists answers 404 instead of the page.
- A view whose code does not load (the network fell, the daemon was updated under an open tab) says so and offers to reload the page, which goes on working: what is typed elsewhere stays.
- Settings leaves the memory of the page when it closes.
