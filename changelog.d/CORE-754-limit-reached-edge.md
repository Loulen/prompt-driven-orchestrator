---
level: minor
---

- A bounded loop can say where it goes when its laps run out: an edge with `limit: true`, from a
  node of the loop to a node outside it or to End. It is followed when the loop asks for one more
  lap and has none left, so a success at the last lap follows its own edge alone, and the Run no
  longer waits for you there. It follows the cap in force: laps given during the Run are played
  first. Its target reads the output of the node that asked for one more lap. A cost cap that is
  reached and a loop closed by hand do not follow it. The canvas draws it in amber, from the frame
  of the loop, with the label "limit reached". Two of them in a loop, one that leaves no bounded
  loop or one with a condition is an error in the editor, and the launch is refused with the same
  words.
- Adding a pipeline to the library from the canvas keeps the `reason:` of an edge into End.
