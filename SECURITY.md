# Security

Please report vulnerabilities privately through GitHub's **Report a vulnerability** (Security → Advisories) on this repository, rather than in a public issue. You'll get a response within a week.

What OpenDerive touches:
- **Your notes:** `~/Library/Application Support/OpenDerive/library.json`, written atomically. An optional Anthropic API key is stored in the same file in plain text, so protect it like any file in your home folder.
- **External programs:** with the matching connection chosen, it runs `claude` or `codex` (found on `PATH` or in their usual install folders). It also runs `python3` or `node` when you run a code block, with a 10-second limit and your user's permissions. Only run code you trust.
- **Network:** `api.anthropic.com` when the API-key connection is used. The CLIs make their own connections. Nothing else.
- **Files:** only files you pick or open with the app. Imports are gated by extension and size, and must be regular files.
- **Links:** only `http`, `https`, `mailto` and `tel` links are handed to macOS.

Supported versions: the latest release.
