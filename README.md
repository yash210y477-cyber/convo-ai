# Convo AI — MVP (Desktop)

Communicate Better. Naturally.

This starter shows better English while you write. The app shows suggestions and you choose what to copy. It does not replace your text by itself.

## What works now

- Rust backend (Axum) on `http://127.0.0.1:8787`
- Cloud AI (any OpenAI-compatible API) and local AI (Ollama)
- Three suggestions for each sentence: Corrected, Natural, Professional
- Extra alternatives and a short "Why?" explanation
- Automatic suggestions after a short typing pause, or `Ctrl+Enter` to ask now
- Desktop app: Tauri (Rust) + React + Vite + TypeScript (uses Windows WebView2)
- Windows floating assistant: select text in another app, press `Ctrl+Shift+E`, then choose Copy or Replace
- Privacy switch (ON/OFF) that is saved: when OFF, the shortcut is paused and no selected text is read

Not in this version: history, Android and iOS keyboards. These come in the next phases.

## Floating assistant (Windows)

1. Start the desktop app (`convo-ai-desktop.exe`). The app starts in the tray with no window. Look for the Convo AI icon near the clock.
2. Select text in any app (for example, a mail client or a chat window).
3. Press `Ctrl+Shift+E`. A small Convo AI window appears near the mouse.
4. Choose **Copy** to put a suggestion on the clipboard, or **Replace** to put it back in the other app.
5. Press `Esc`, the `×` button, or click outside the popup to close it.

Privacy:

- Convo AI reads the selected text only when you press `Ctrl+Shift+E`. Nothing is read in the background.
- Turn **Privacy** OFF in the main window or in the popup to pause the shortcut. The setting is saved on this PC.
- The popup closes when it loses focus. This keeps your selection in the other app and does not leave your text on screen.
- Convo AI sends the selected text only to the AI provider you choose (cloud or local Ollama). It does not save it.

If you select text in an app that runs as administrator, run Convo AI as administrator too. Windows blocks key presses from normal apps to administrator apps.

If `Ctrl+Shift+E` is used by another app, the main window shows a warning. The shortcut then does not work until the other app releases it.

## Folder structure

```
convo-ai/
├── backend/                 Rust API server
│   ├── .env.example
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs          routes and handlers
│       ├── config.rs        reads .env values
│       ├── models.rs        request / response types
│       ├── prompts.rs       system prompt for the AI
│       └── ai.rs            cloud + local AI calls
├── desktop/                 Tauri (Rust) + React app
│   ├── src-tauri/           Rust desktop layer (Tauri)
│   │   ├── src/main.rs      windows, shortcut, tray, privacy, capture/paste
│   │   ├── capabilities/
│   │   │   └── default.json
│   │   ├── icons/
│   │   ├── tauri.conf.json
│   │   ├── build.rs
│   │   └── Cargo.toml
│   ├── src/
│   │   ├── main.tsx
│   │   ├── bridge.ts          safe bridge from the page to Tauri commands
│   │   ├── App.tsx            main editor window
│   │   ├── Floating.tsx       small floating assistant window
│   │   ├── global.d.ts        types for the desktop bridge
│   │   ├── api.ts
│   │   └── styles.css
│   ├── index.html
│   ├── package.json
│   ├── tsconfig.json
│   └── vite.config.ts
└── README.md
```

## API endpoints

| Method | Path | Function |
| --- | --- | --- |
| GET | `/health` | Check that the server runs |
| GET | `/api/v1/settings` | Show provider settings (no keys) |
| POST | `/api/v1/suggest` | Get suggestions |

Request body:

```json
{
  "text": "I am waiting from morning",
  "tone": "casual",
  "provider": "auto"
}
```

`tone`: `both` (default), `casual`, `professional`.
`provider`: `auto` (default), `cloud`, `local`.

Response:

```json
{
  "original": "I am waiting from morning",
  "corrected": "I have been waiting since morning.",
  "natural": "I've been waiting since morning.",
  "professional": "I've been waiting since this morning.",
  "alternatives": ["I've been waiting all morning."],
  "explanation": "Use 'since' with a starting point in time.",
  "detected_tone": "casual"
}
```

## Run on Windows 11

You need: Rust (rustup), Node.js 18+ and optionally Ollama.

Install Rust one time (in PowerShell):

```powershell
winget install Rustlang.Rustup
```

Rust on Windows also needs a C linker. If `cargo build` says `dlltool.exe` is not found or the linker fails, install WinLibs (MinGW-w64) and put its `bin` folder in `PATH`. Use a path with no spaces (for example `C:\mingw64\bin`):

```powershell
winget install BrechtSanders.WinLibs.POSIX.UCRT
```

Restart the terminal after the install.

### 1. Backend

```powershell
cd convo-ai\backend
Copy-Item .env.example .env
cargo run
```

The server starts on `http://127.0.0.1:8787`. Check it in a browser: `http://127.0.0.1:8787/health`.

The desktop app calls port 8787. If you change `CONVO_PORT` in `backend\.env`, also change `API_BASE` in `desktop\src\api.ts`.

The server binds `127.0.0.1` on your PC. On Render it uses Render's `PORT` value and binds `0.0.0.0`. You can also set `CONVO_HOST` to pick the address yourself.

### 2. Local AI (optional)

```powershell
ollama pull qwen2.5:3b
ollama serve
```

### 3. Cloud AI (optional)

Open `backend\.env` and set:

```
CLOUD_API_KEY=your_key_here
CLOUD_BASE_URL=https://api.openai.com/v1
CLOUD_MODEL=gpt-4o-mini
```

The key stays in the backend. It never goes to the desktop or React code.

For OpenRouter, use `CLOUD_BASE_URL=https://openrouter.ai/api/v1` and a model name like `google/gemma-4-31b-it:free`.

Cloud model fallback: if a cloud model fails, hits a rate limit, or takes longer than 25 seconds, the backend tries the next model in the background. Set the order with `CLOUD_FALLBACK_MODELS` (comma-separated models to try after `CLOUD_MODEL`), or with `CLOUD_MODELS` (the full list). For OpenRouter, when both are empty, the backend uses default free models.

`provider = auto` uses cloud first, then local Ollama. If both are not ready, the app shows an error and tells you what to set.

### 4. Desktop app (Tauri)

The desktop window is made with Tauri. It uses the WebView2 runtime that is already in Windows 11, not its own Chrome. Memory use is much lower than Electron.

Build the page, then build the Rust app:

```powershell
cd convo-ai\desktop
npm install
npm run build
cd src-tauri
cargo build --release
```

The app is `convo-ai\desktop\src-tauri\target\release\convo-ai-desktop.exe`. Run it:

```powershell
.\target\release\convo-ai-desktop.exe
```

If the build fails in `windres` with `No such file or directory` and your folder path has spaces, map a drive letter for the build:

```powershell
subst Q: "C:\Users\<you>\Convo AI"
cd Q:\convo-ai\desktop\src-tauri
cargo build --release
subst Q: /D
```

The exe is in the same folder.

It starts hidden in the tray, and `Ctrl+Shift+E` works at once. Click the tray icon to open the main window. Use **Quit Convo AI** in the tray menu to stop the app.

To open the main window at start, add `--window`. The app sets itself to start with Windows (tray only). Turn this off with **Start with Windows** in the tray menu.

`npm run app` builds and runs the app. `npm run dev` starts the Vite server for UI work only.

## Deploy the backend on Render

Render can host the Rust backend as a web service. The Tauri desktop app still runs on Windows.

1. Push this folder to GitHub.
2. In Render, choose **New → Web Service** and select the repository.
3. Set **Root Directory** to `backend`.
4. Set **Runtime** to Rust, **Build Command** to `cargo build --release`, and **Start Command** to `./target/release/convo-ai-backend`.
5. Set **Health Check Path** to `/health`.
6. In **Environment**, add `CLOUD_API_KEY` and, if needed, `CLOUD_BASE_URL` and `CLOUD_MODEL`.

Notes:

- Local Ollama does not run on Render. The cloud AI is used there.
- To use the deployed backend, set `API_BASE` in `desktop\src\api.ts` to your Render URL (for example `https://convo-ai-xxxx.onrender.com`).
- The free plan sleeps when no one uses it. The first request after sleep is slow.

## Notes

- The project name "Convo AI" is a proposal. Check trademarks and domains before public use.
- Request limits: text must not be empty and must be 4000 characters or less.
- The backend allows browser requests only from the Convo AI windows (Tauri `tauri.localhost`, the Vite dev server) and the old Electron page. It does not allow all origins.
- Next phase: SQLite history and a learning profile, then the Android keyboard (IME) and the iOS keyboard extension.
