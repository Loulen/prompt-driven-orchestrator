# Reverse proxy

The daemon listens on `0.0.0.0:<port>` without authentication or TLS.

Put authentication and TLS in front of PDO before exposing it beyond a trusted network.

Behind a proxy on the same machine, start the daemon with `--bind 127.0.0.1`.

Set every public browser origin as an exact `scheme://host[:port]` value, for example
`PDO_ALLOWED_WS_ORIGINS="https://pdo.example.tld,https://pdo.internal:8443" pdo daemon`.

| Setting | Behavior |
| --- | --- |
| Default WebSocket origins | `localhost` and `127.0.0.1:<port>`, and the origin of the Public URL |
| Extra WebSocket origins | Comma-separated `PDO_ALLOWED_WS_ORIGINS` values |
| WebSocket routes | `/ws` and `/sessions/<id>/pty` |
| TLS proxy | The UI uses `wss://` automatically |

Set the **Public URL** (Settings › General › Public URL, or `PDO_PUBLIC_URL`) to the address
browsers use, for example `https://pdo.example.tld`. Agents receive it and print their links with
it, and `pdo page mount` prints page addresses under it. Without it, those links use the machine's
address, `http://<host name>:<port>`, which bypasses the proxy (`http://localhost:<port>` for a
daemon bound to the loopback, reachable from the daemon's machine only). The Public URL's origin
opens the WebSockets without `PDO_ALLOWED_WS_ORIGINS`; list there the other origins browsers use.
Whoever may change the Public URL (the right to update the instance settings) thus chooses a
WebSocket origin too, terminals included: keep that right to administrators.

Add `PDO_ALLOWED_WS_ORIGINS` to the service environment when the daemon runs as a service. Keep it
in a `pdo.service.d/override.conf` drop-in, which survives unit rewrites including Update (see
[`pdo service install`](cli.md#cli-commands)).

## Port mounts through a proxy

A port mount (`pdo page mount <name> --port <port>`) is served at its own origin,
`<name>.<Pages domain>`. The **Pages domain** is set in Settings › General (`pages_domain`), else
`PDO_PAGES_DOMAIN`, else `pages.<host of the Public URL>` (`pages.localhost` for a daemon reached on
`localhost`, which browsers resolve to the loopback with no DNS). Behind a proxy:

| Requirement | Why |
| --- | --- |
| A DNS record and a TLS certificate for `*.<Pages domain>`, pointing at the proxy | Each mount has its own host name |
| The proxy sends `*.<Pages domain>` to the daemon with the original `Host` | The daemon answers a mount by its `Host`; a request for a mount never reaches PDO's API |
| The proxy forwards the upgrade, as for PDO's own WebSockets | The app's WebSockets go through the same proxy |

The app receives its own `Host` (`127.0.0.1:<port>`), the mount's in `X-Forwarded-Host`, and
`X-Forwarded-Proto` as the proxy in front of PDO sent it (else the scheme of the Public URL): set it
in the proxy, so a client cannot claim `https` itself.

The daemon replaces the app's `X-Frame-Options` and `frame-ancestors` with `frame-ancestors <Public
URL>`: PDO may frame the app, no other site may. PDO's frame is sandboxed without
`allow-top-navigation`: an app that breaks out of frames cannot replace PDO.

A person enters a mount by its entry link, `<Public URL>/pages/<name>/open`: PDO checks the right to
read the page and redirects to `<name>.<Pages domain>/__pdo/enter` with a one-use ticket, which the
mount's origin trades for its cookie `__pdo_mount` (host-only, `Secure` when the Public URL is
https). The proxy must pass the `Cookie` and `Set-Cookie` headers of both origins unchanged.

Since a mount's origin is same-site with PDO, PDO refuses with a 403 any request that is not a GET,
HEAD or OPTIONS, and any WebSocket, that a browser sends from another site or a neighbour one
(`Sec-Fetch-Site`, else `Origin`); an origin listed in `PDO_ALLOWED_WS_ORIGINS` passes. The proxy
must not strip those headers.

PDO frames a mount only when the cookie can follow: `SameSite=Lax` is sent in a frame only when the
Pages domain is same-site with PDO (`pages.pdo.example.net` under `pdo.example.net`). On a local
daemon, `*.pages.localhost` is another site than `localhost`: the browser drops the cookie in the
frame, and the mount answers a page (`/__pdo/check`) that opens the app in its own tab. To frame it
locally, reach PDO at a host with a dot, such as `http://pdo.localhost:<port>` as its Public URL:
the Pages domain becomes `pages.pdo.localhost`, same-site with it.

## WebSockets through a proxy

The UI keeps two kinds of WebSocket open: `/ws` (the live stream of Runs, Triggers, Projets and
Pipelines) and `/sessions/<id>/pty` (one per node terminal). The proxy must forward the upgrade and
must not close a quiet socket.

| Requirement | Why |
| --- | --- |
| Forward `Upgrade` and `Connection: upgrade` over HTTP/1.1 | Without them the upgrade fails and the terminal stays `disconnected` |
| Read timeout above 30 s (`proxy_read_timeout` in nginx; its 60 s default is enough) | The daemon beats `/ws` every 5 s and each terminal socket every 10 s, so a socket is never idle longer than that; a timeout under the beat cuts a terminal whose agent is thinking. With Runners an extension provides, set it above 60 s (120 s): an import into a node waits up to a minute for a silent Runner before it says why it failed |
| No response buffering on these routes (`proxy_buffering off`) | Buffered frames reach the browser late, or in bursts |
| Body size at or above `max_attachments_mb` (`client_max_body_size`) | Attachments of a new Run and files imported into a node travel in one request each (see [Attachments through a proxy](#attachments-through-a-proxy)) |

```nginx
map $http_upgrade $connection_upgrade {
    default upgrade;
    ''      close;
}

server {
    # … listen, server_name, TLS, authentication …

    location / {
        proxy_pass http://127.0.0.1:5172;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $connection_upgrade;
        proxy_set_header Host $host;
        proxy_read_timeout 3600s;
        proxy_send_timeout 3600s;
        proxy_buffering off;
        client_max_body_size 64m;   # ≥ max_attachments_mb
    }
}
```

When a socket drops anyway (network cut, proxy restart, laptop asleep), the UI recovers without a
reload:

- the UI opens a socket only after an HTTP request to the daemon succeeded; while it fails, that
  request repeats, about 1 s, then twice as long each time up to about 30 s;
- a socket silent for longer than its delay (15 s for `/ws`, 30 s for a terminal) is closed and
  reopened that way, and so is a socket whose browser went offline;
- after each reopening of `/ws`, each return to the tab and each return of the network, the UI
  re-reads its whole state (Runs, the open Run, sessions, Triggers and their pause, Projets,
  Pipelines); the daemon sends `resync` to a client that lost messages, with the same effect;
- a node terminal whose connection fell shows `Terminal connection closed` with a **Reconnect**
  button, and reattaches on its own (see [terminal.md](terminal.md)).

## Attachments through a proxy

A Run's attachments travel in one multipart `POST /runs`. The daemon's own budget is
`max_attachments_mb` in Settings (50 MB by default), but a reverse proxy checks the body size
first, and nginx refuses anything over 1 MB unless told otherwise (#839).

| Symptom | Meaning | Fix |
| --- | --- | --- |
| `The server in front of PDO … refused the request body (413)` | The proxy's body limit, not PDO's: the refusal carried no PDO error body | Raise `client_max_body_size` (nginx) or the equivalent, at or above `max_attachments_mb` |
| `attachments exceed the per-run limit of N MB` | PDO's own budget | Raise `max_attachments_mb` in Settings or attach less |
| `Upload interrupted … the network or a proxy in front of PDO cut the connection` | The connection dropped before the daemon answered | Check the proxy's timeouts (`client_body_timeout`, `proxy_read_timeout`) and the link |
| `Upload timed out after Ns` | Nothing answered within the upload budget (a minute plus ten seconds per MB) | Same as above; the CLI applies the same wait |
| `upload interrupted while reading attachment X` (400 from the daemon) | The body was cut mid-stream between the proxy and the daemon | Check the proxy's `proxy_request_buffering` / timeouts |

```nginx
location / {
    client_max_body_size 64m;   # ≥ max_attachments_mb
    proxy_pass http://127.0.0.1:5172;
}
```

## Terminal on a remote origin

If a terminal pane shows `disconnected` on a remote origin, the daemon rejected the WebSocket
origin: add it to `PDO_ALLOWED_WS_ORIGINS`. If it connects and then shows `Terminal connection
closed` after a while, the proxy closed it: check the upgrade headers and the read timeout in
[WebSockets through a proxy](#websockets-through-a-proxy). Copy and paste in the pane are covered in
[terminal.md](terminal.md).
