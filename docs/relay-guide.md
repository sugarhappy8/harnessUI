# Run your own relay for My computers

Use this guide if you want to reach your own computers away from home without using n0's public
relay. Running your own relay keeps the relay on a small server you control, and restricts it so
only your own computers can use it.

> **Privacy note:** Your messages are always encrypted end to end between your two computers using
> QUIC and TLS 1.3 with the keys pinned when you paired them. Neither n0's relay nor your own relay
> can read or change your chats. A relay can only see both computers' public internet addresses,
> when they talk, and how much data passes through.

## What you need

- A small Linux server (a 1 vCPU / 512 MB VPS is plenty) with a public IP address.
- A domain name pointing to that server (for example, `relay.example.com`).
  - harnessUI requires `https://` with a DNS hostname (at most 100 characters, no IP literals, no
    paths, no query string, no username/password).
- Open firewall ports on the server:
  - **TCP 443** (HTTPS relay traffic)
  - **TCP 80** (Let's Encrypt HTTP-01 challenge, if you use built-in Let's Encrypt)
  - **UDP 7842** (QUIC address discovery, so your computers can find each other directly whenever
    their networks allow hole-punching)

## 1. Install `iroh-relay` 1.7.0

harnessUI pins **`iroh` 1.7.0** (matching `iroh-relay` 1.7.0). Install the matching relay server
binary on your Linux server:

```bash
cargo install iroh-relay --version 1.7.0 --locked --features server
```

*(Alternatively, download the `iroh-relay` 1.7.0 release binary from the iroh project.)*

## 2. Find each computer's id

On each computer you want to connect:

1. Open **Settings → My computers**.
2. Switch on **Use from anywhere** (or start sharing) and choose **My own relay**.
3. Under **This computer's id**, click **Copy**.

The id is a 64-character lowercase hexadecimal string (your computer's public endpoint id — safe to
paste into your relay's config).

## 3. Configure the relay with an allowlist

Create `/etc/iroh-relay/relay.toml` on your server and list only your own computers' ids under
`access.allowlist`:

```toml
enable_relay = true
enable_quic_addr_discovery = true
enable_metrics = false

[access]
allowlist = [
  "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
]

[tls]
cert_mode = "LetsEncrypt"
hostname = "relay.example.com"
contact = "you@example.com"
cert_dir = "/var/lib/iroh-relay/certs"
prod_tls = true
```

- If you already terminate TLS with your own certificate files (for example via Certbot or Caddy),
  set `cert_mode = "Manual"` and set `manual_cert_path` and `manual_key_path` instead.
- If a computer is not in `access.allowlist`, the relay refuses it and harnessUI shows:
  *"Your relay refused this computer. Put this computer's id on the relay's list, then try again."*

## 4. Start the relay

Run `iroh-relay` under systemd (or directly to test):

```bash
iroh-relay --config-path /etc/iroh-relay/relay.toml
```

## 5. Point harnessUI at your relay

On each of your computers:

1. Open **Settings → My computers**.
2. Switch on **Use from anywhere**.
3. Choose **My own relay** and enter `https://relay.example.com`.
4. Save — the status line updates to **Ready from anywhere** once connected.

When pairing a new computer away from home, make sure you add the new computer's id to
`access.allowlist` on the server (and restart or reload `iroh-relay`) before scanning or pasting
the pairing code.

## Troubleshooting

- **"Can't reach the relay."** Check DNS for your hostname, confirm TCP 443 is open, and verify
  `iroh-relay` is running. Your home network still works even when the relay is unreachable.
- **"Your relay refused this computer."** Copy **This computer's id** in full (64 hex characters)
  and add it to `access.allowlist`, then restart `iroh-relay`.
- **"Your relay's certificate couldn't be checked."** Make sure your certificate matches the exact
  hostname you entered and is trusted by your operating system (self-signed certificates are
  refused).
- **Direct connections never form (always shows "through the relay").** Confirm UDP 7842 is open
  and `enable_quic_addr_discovery = true` is set in `relay.toml`.
