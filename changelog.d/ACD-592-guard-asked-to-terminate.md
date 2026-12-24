---
level: minor
api: minor
---

- **Behavior change**: the pilot guard of a hosted session is now asked for terminating it too,
  through the Host and by the session's id. Whoever it refuses does not end the session: `403`
  with its sentence, or `404` without one when the refusal is concealed. An extension that ends
  its guarded sessions on behalf of an Actor needs that Actor to pass the guard. Sessions without
  a guard are unchanged. An extension that relies on it asks for contract 1.7.
