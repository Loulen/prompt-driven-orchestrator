---
level: patch
---

- When the agent of one item of a collection dies, PDO now says so, whichever item it is: the item
  and its node read `interrupted` within 30 seconds, and the Run waits for you until every dead item
  is started again, while the other items finish their work. Before, only the death of the last item
  was told, and the end of another item erased it: the Run stayed `running` for ever. A Run already
  stuck this way asks for you at the first check after the update; `pdo run reopen <run>` starts its
  dead items again, and `pdo node recover <run> <node> --iter <n>` starts one. Finished items keep
  their results.
- A start of the daemon, and the loss of a Runner, now check every item at work too.
