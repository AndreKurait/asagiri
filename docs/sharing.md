# Sharing

Asagiri does not operate a hosted sharing service. Sharing is disabled until you
configure a server that implements the Share protocol.

Set `ASAGIRI_SHARE_SERVER=share.example.org:443` before starting Asagiri, or set
`server` in `~/.asagiri/share.json`. Then run `asagiri share login`. Your server
operator controls sign-in, domain names, quotas, abuse reporting, and retention.
Use a server you trust. A shared link is public to anyone who has its address.

Asagiri does not sign in to, send reports to, or open tunnels through Kiri's
hosted infrastructure by default. The protocol implementation is retained for
people running their own compatible service; this repository does not include
a hosted service or promise compatibility with a third-party service.

For local development, prefer container names and ports bound to loopback:

```sh
docker run --rm -p 127.0.0.1:8080:80 nginx:alpine
```

## Using your own tunnel

Asagiri has no built-in tunnel provider, and a Cloudflare Tunnel provider is
not planned ([Kiri #488](https://github.com/libracoder/kiri/issues/488),
[#233](https://github.com/AndreKurait/asagiri/issues/233)). Upstream Kiri
declined a built-in one and offers Cloudflare only through its own signed
plugin platform, which Asagiri does not have. A tunnel client that runs as an
ordinary container works without any Asagiri support. For example, with
Cloudflare's `cloudflared`, put the app and the tunnel on one user-defined
network:

```sh
docker network create web
docker run -d --name app --network web nginx:alpine
```

A quick tunnel prints a random `trycloudflare.com` address; stop the container
to close it:

```sh
docker run --rm --network web cloudflare/cloudflared:latest tunnel --no-autoupdate --url http://app:80
```

For your own domain, create the tunnel and its public hostname in the
Cloudflare dashboard, route the hostname to `http://app:80`, and run the
connector with the tunnel token. The token is a credential: keep it in a file
such as `cloudflared.env` containing `TUNNEL_TOKEN=...`, not on the command
line.

```sh
docker run -d --name tunnel --network web --env-file cloudflared.env cloudflare/cloudflared:latest tunnel --no-autoupdate run
```

Anyone with the address can reach the app. Asagiri does not manage the
tunnel's DNS records, credentials or lifetime, and the project has not tested
this recipe against a Cloudflare account.

For problems with Asagiri itself, use this repository's issues. Report security
vulnerabilities through **Security → Report a vulnerability**.
