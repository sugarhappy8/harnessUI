# Adding MCP servers

harnessUI can use tools from any [Model Context Protocol](https://modelcontextprotocol.io)
server, alongside its built-in tools (files, terminal, git, browser, computer use,
skills). Every tool, built-in or added, goes through the same approval cards, per-chat
toggles and audit log.

## Before you add one

An MCP server you add **runs with your own permissions**. It can read and change anything
you can. Only add servers you trust, from sources you trust. The app asks you to confirm
this when you add a server, and records that you did.

## Adding a server

Open **Settings → MCP servers → Add servers** and paste a configuration. The app accepts the
formats other apps use, so you can usually copy a server's README example as it is.

Claude Desktop and Cursor format:

```json
{
  "mcpServers": {
    "filesystem-docs": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/Users/me/Documents"]
    }
  }
}
```

VS Code format:

```json
{
  "servers": {
    "weather": {
      "type": "stdio",
      "command": "uvx",
      "args": ["weather-mcp"],
      "env": { "WEATHER_API_KEY": "..." }
    }
  }
}
```

A remote server over Streamable HTTP:

```json
{
  "mcpServers": {
    "tickets": {
      "type": "http",
      "url": "https://mcp.example.com/mcp",
      "headers": { "Authorization": "Bearer ..." }
    }
  }
}
```

### Secrets

Values in `env` and `headers` are moved to your system keychain when you save; the
database keeps only a reference, and an exported configuration leaves them out. If a
token appears in `args` or in a URL (for example `--api-key abc123` or
`https://user:password@host`), the app offers to move it to the keychain and leaves a
placeholder such as `${secret:tickets-token}` in its place.

### What the server receives

A local server starts with a short list of environment variables (PATH, your home and
temporary folders, and the few Windows needs) plus the `env` from its configuration. It
does not inherit everything set in your shell, so keys you keep there are not handed to
it.

## Using its tools

- A newly added server's tools start **off** in every chat. Turn them on in a chat's tool
  list (the toggle next to each tool, or the whole server at once).
- If a server changes a tool's name, description or schema, or adds a new tool later, that
  tool starts off again and loses any grants, so a server cannot quietly change what you
  approved.
- Each call shows an approval card with the server, the tool and the full arguments.
  *Allow this tool in this chat* covers that tool with exactly those arguments. If you tick
  *allow any arguments* for a tool, a grant covers every call to it.
- Tools the server marks as destructive always ask. You can mark any tool *always ask*
  yourself. A server saying a tool is read-only never skips a prompt.
- **Stop** cancels a running call. For a local server the app sends the cancel and, if the
  server does not stop, ends its process half a second later and restarts it the next
  time it is needed.

## Servers that need you to sign in

Some hosted MCP servers ask you to sign in to your account (OAuth). Add such a server by its
address, as any other hosted server (see [Adding a server](#adding-a-server)). It then shows
**Needs sign-in**: in **Settings → MCP servers**, press **Sign in** next to it and finish in your
browser within 5 minutes. The sign-in is kept in your system keychain. **Sign out** removes it.

A server that takes a token instead, such as GitHub's hosted server, needs no sign-in: put the
token in a header when you add the server, and harnessUI keeps the token in the keychain.

### Servers that use the old SSE transport

A server that only speaks the old HTTP+SSE transport can still be used through a small bridge,
`mcp-remote`, which runs on this computer as a local server:

1. Install Node.js from nodejs.org.
2. Open **Settings → MCP servers → Add servers** and paste a configuration like this one. Put
   the server's address in place of `the-server-address`, and give the server any name in place
   of `notes`:

   ```json
   {
     "mcpServers": {
       "notes": {
         "command": "npx",
         "args": ["-y", "mcp-remote", "https://the-server-address/mcp"]
       }
     }
   }
   ```

3. Press **Check**, tick the box next to the warning about local servers, and press **Add server**.
   The app starts the server. If the service needs you to sign in, your browser opens its sign-in
   page: sign in there as soon as it opens. The app waits about a minute for the server to start,
   so finish the sign-in within that time. The first start is the slowest, because `npx` downloads
   the bridge then (see [Troubleshooting](#troubleshooting)).
4. Turn the server's tools on in a chat, as for any other server (see
   [Using its tools](#using-its-tools)).

**Warning:** `mcp-remote` keeps your sign-in in a folder called `.mcp-auth` in your home folder,
not in the keychain. Anyone who can read that folder can use your sign-in. To sign out, delete
the folder. It is a hidden folder on a Mac: in Finder, press Command-Shift-period to show it.

## Troubleshooting

Each server shows **Starting**, **Running**, **Failed** (with the reason) or **Stopped**,
and the last lines of its error output next to any start-up error.

| What you see | What to do |
|---|---|
| "This server needs Node.js, which isn't installed" | Install Node.js from nodejs.org, then press Restart. The same message names uv/Python or Docker when those are missing. |
| It stays on Starting for a while the first time | `npx -y` and `uvx` download the server on first use; the app waits up to 60 seconds. |
| The server did not finish starting within 60 seconds | The app stops a server that has not started within a minute. Press **Restart**, and sign in again if your browser asks you to. The bridge is usually downloaded by then, so the second start is quicker. |
| "uses the legacy SSE transport, which is not supported" | The server only speaks the old HTTP+SSE transport. Run it through the `mcp-remote` bridge as a local server instead; [Servers that use the old SSE transport](#servers-that-use-the-old-sse-transport) has the steps. |
| "this server needs you to sign in: open Settings, MCP servers and choose Sign in" | Press **Sign in**: see [Servers that need you to sign in](#servers-that-need-you-to-sign-in). |
| "the server did not accept the Authorization header in this server's configuration" | The token in the header is wrong or no longer valid. Remove the server and add it again with a new token. |
| "which only the app this config was written for can fill in" | The configuration has a placeholder such as `${input:token}` or `${env:TOKEN}` that harnessUI does not fill in. Put the real value in its place; the app moves it to the keychain when you save. |
| macOS asks to install developer tools | The app never runs Apple's `python3` or `git` stubs; install the Command Line Tools (`xcode-select --install`) or a real Python. |
| A tool is greyed out with a schema error | The server's input schema uses something the app refuses for safety (for example a `$ref` to another file or URL). Ask the server's author to inline it. |

## Prompts and resources

A connected server's prompts are in the message box's `/` list and `+` menu. Its resources are
under `@`, with a preview before one is attached.

## What is not supported in version 1

Skills served over MCP, `.mcpb` bundles, and the legacy HTTP+SSE transport. Servers that ask the app to sample from the model are refused; a
request for roots gets an empty list; a request for user input is declined.
