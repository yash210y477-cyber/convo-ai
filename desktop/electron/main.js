const {
  app,
  BrowserWindow,
  globalShortcut,
  ipcMain,
  clipboard,
  screen,
  Notification,
} = require("electron");
const { execFile } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const SHORTCUT = "CommandOrControl+Shift+E";
const SHORTCUT_LABEL = "Ctrl+Shift+E";
const DEV_URL = process.env.VITE_DEV_SERVER_URL || "http://127.0.0.1:5173";
// `npm run dev` passes --dev to use the Vite server. `npm start` uses the built page.
const isDev = process.argv.includes("--dev") || Boolean(process.env.VITE_DEV_SERVER_URL);

let mainWindow = null;
let floatingWindow = null;
let floatingLoaded = false;
let floatingBlurTimer = null;
let floatingState = null;
let targetHwnd = "";
let privacyOn = true;
let shortcutRegistered = false;
let capturing = false;
let isQuitting = false;

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// ---- Privacy setting (saved in the user data folder) ----

function settingsFile() {
  return path.join(app.getPath("userData"), "settings.json");
}

function loadPrivacy() {
  try {
    const data = JSON.parse(fs.readFileSync(settingsFile(), "utf8"));
    return data.privacyOn !== false;
  } catch {
    return true;
  }
}

function savePrivacy() {
  try {
    fs.mkdirSync(path.dirname(settingsFile()), { recursive: true });
    fs.writeFileSync(settingsFile(), JSON.stringify({ privacyOn }, null, 2));
  } catch (error) {
    console.error("Could not save privacy setting:", error);
  }
}

function broadcastPrivacy() {
  for (const win of BrowserWindow.getAllWindows()) {
    if (!win.isDestroyed() && !win.webContents.isDestroyed()) {
      win.webContents.send("privacy:changed", privacyOn);
    }
  }
}

// ---- Windows: send Ctrl+C or Ctrl+V to the target app ----

function runClipboardScript(action, hwnd = "") {
  return new Promise((resolve, reject) => {
    if (process.platform !== "win32") {
      reject(new Error("The floating assistant works on Windows in this version."));
      return;
    }
    const script = path.join(__dirname, "scripts", "clipboard.ps1");
    const args = [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      script,
      "-Action",
      action,
    ];
    if (hwnd) args.push("-Hwnd", String(hwnd));

    execFile(
      "powershell.exe",
      args,
      { windowsHide: true, timeout: 8000 },
      (error, stdout, stderr) => {
        if (error) reject(new Error(stderr || error.message));
        else resolve(stdout.trim());
      },
    );
  });
}

// Read the selected text only when the user presses the shortcut.
async function captureSelection() {
  const oldText = clipboard.readText();
  const oldImage = clipboard.readImage();
  clipboard.clear();

  try {
    const hwnd = await runClipboardScript("copy");

    let text = "";
    const deadline = Date.now() + 1000;
    while (Date.now() < deadline) {
      const value = clipboard.readText();
      if (value && value.trim()) {
        text = value;
        break;
      }
      await delay(35);
    }

    if (!text) return null;
    return { text, hwnd };
  } finally {
    // Put the user's clipboard back. Copy and Replace write to it later if chosen.
    try {
      if (!oldImage.isEmpty()) clipboard.writeImage(oldImage);
      else if (oldText) clipboard.writeText(oldText);
      else clipboard.clear();
    } catch {
      // The clipboard can be busy for a moment. Nothing else to do here.
    }
  }
}

// ---- Windows ----

function rendererPreferences() {
  return {
    preload: path.join(__dirname, "preload.js"),
    contextIsolation: true,
    nodeIntegration: false,
    sandbox: true,
  };
}

function loadRenderer(win, hash) {
  if (isDev) {
    return win.loadURL(hash ? `${DEV_URL}/#${hash}` : DEV_URL);
  }
  const file = path.join(__dirname, "..", "dist", "index.html");
  return hash ? win.loadFile(file, { hash }) : win.loadFile(file);
}

function createMainWindow() {
  mainWindow = new BrowserWindow({
    width: 1100,
    height: 760,
    minWidth: 820,
    minHeight: 560,
    backgroundColor: "#0f0f1a",
    title: "Convo AI",
    webPreferences: rendererPreferences(),
  });

  mainWindow.on("closed", () => {
    mainWindow = null;
    // There is no tray icon. Closing the main window quits the app.
    if (!isQuitting) app.quit();
  });

  void loadRenderer(mainWindow, null);
}

function positionFloating() {
  if (!floatingWindow || floatingWindow.isDestroyed()) return;
  const cursor = screen.getCursorScreenPoint();
  const display = screen.getDisplayNearestPoint(cursor);
  const area = display.workArea;
  const [width, height] = floatingWindow.getSize();
  const margin = 12;

  let x = Math.round(cursor.x - width / 2);
  let y = Math.round(cursor.y - height - 18);
  if (y < area.y + margin) {
    y = Math.round(cursor.y + 24);
  }
  x = Math.max(area.x + margin, Math.min(x, area.x + area.width - width - margin));
  y = Math.max(area.y + margin, Math.min(y, area.y + area.height - height - margin));
  floatingWindow.setPosition(x, y, false);
}

function createFloatingWindow() {
  floatingLoaded = false;
  floatingWindow = new BrowserWindow({
    width: 440,
    height: 580,
    minWidth: 380,
    minHeight: 320,
    show: false,
    frame: false,
    resizable: true,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    backgroundColor: "#0f0f1a",
    title: "Convo AI",
    webPreferences: rendererPreferences(),
  });

  floatingWindow.setAlwaysOnTop(true, "floating");

  // A small assistant window should not stay open while the user works elsewhere.
  floatingWindow.on("blur", () => {
    clearTimeout(floatingBlurTimer);
    floatingBlurTimer = setTimeout(() => {
      floatingBlurTimer = null;
      if (
        floatingWindow &&
        !floatingWindow.isDestroyed() &&
        floatingWindow.isVisible() &&
        !floatingWindow.isFocused()
      ) {
        hideFloating();
      }
    }, 120);
  });

  floatingWindow.webContents.on("before-input-event", (event, input) => {
    if (input.type === "keyDown" && input.key === "Escape") {
      event.preventDefault();
      hideFloating();
    }
  });

  floatingWindow.webContents.on("did-finish-load", () => {
    floatingLoaded = true;
    if (!floatingWindow || floatingWindow.isDestroyed()) return;
    // The page asks for the current text with floating:ready.
    if (floatingState) {
      positionFloating();
      floatingWindow.show();
      floatingWindow.focus();
    }
  });

  floatingWindow.on("closed", () => {
    clearTimeout(floatingBlurTimer);
    floatingBlurTimer = null;
    floatingWindow = null;
    floatingLoaded = false;
  });

  void loadRenderer(floatingWindow, "floating");
}

function showFloating(state) {
  floatingState = state;

  if (!floatingWindow || floatingWindow.isDestroyed()) {
    createFloatingWindow();
    return;
  }
  if (!floatingLoaded) return;

  clearTimeout(floatingBlurTimer);
  floatingBlurTimer = null;
  positionFloating();
  floatingWindow.webContents.send("floating:state", state);
  floatingWindow.show();
  floatingWindow.focus();
}

function hideFloating() {
  clearTimeout(floatingBlurTimer);
  floatingBlurTimer = null;
  floatingState = null;
  targetHwnd = "";
  if (floatingWindow && !floatingWindow.isDestroyed()) {
    floatingWindow.hide();
    if (!floatingWindow.webContents.isDestroyed()) {
      floatingWindow.webContents.send("floating:reset");
    }
  }
}

// Triggered only by the global shortcut. Nothing is read in the background.
async function triggerFloating() {
  if (!privacyOn || capturing) return;

  // The shortcut was pressed while the popup already has focus. Do not copy again.
  if (floatingWindow && floatingWindow.isVisible() && floatingWindow.isFocused()) {
    floatingWindow.focus();
    return;
  }

  capturing = true;
  try {
    const captured = await captureSelection();
    if (!privacyOn) return;

    if (!captured) {
      targetHwnd = "";
      showFloating({
        text: "",
        error: "No text is selected. Select text in another app, then press Ctrl+Shift+E.",
      });
      return;
    }

    targetHwnd = captured.hwnd;
    showFloating({ text: captured.text, error: null });
  } catch (error) {
    console.error("Could not read the selected text:", error);
    if (!privacyOn) return;
    targetHwnd = "";
    showFloating({
      text: "",
      error: "Convo AI could not read the selected text. Select it again and press Ctrl+Shift+E.",
    });
  } finally {
    capturing = false;
  }
}

// ---- IPC ----

ipcMain.handle("privacy:get", () => ({
  privacyOn,
  shortcut: SHORTCUT_LABEL,
  shortcutRegistered,
}));

ipcMain.handle("privacy:set", (_event, on) => {
  privacyOn = Boolean(on);
  savePrivacy();
  if (!privacyOn) hideFloating();
  broadcastPrivacy();
  return privacyOn;
});

ipcMain.handle("floating:ready", () => floatingState);

ipcMain.on("floating:close", () => hideFloating());

ipcMain.handle("floating:copy", (_event, value) => {
  if (typeof value !== "string" || !value.trim()) {
    throw new Error("There is no suggestion to copy.");
  }
  clipboard.writeText(value);
  return true;
});

ipcMain.handle("floating:replace", async (_event, value) => {
  if (!privacyOn) {
    return { ok: false, error: "Privacy is OFF. Turn it on before you use the shortcut." };
  }
  if (typeof value !== "string" || !value.trim()) {
    return { ok: false, error: "There is no suggestion to replace with." };
  }
  if (!targetHwnd) {
    return { ok: false, error: "Convo AI lost the target app. Select the text again." };
  }

  const hwnd = targetHwnd;
  // The user chose Replace, so the new text goes on the clipboard for Ctrl+V.
  clipboard.writeText(value);
  hideFloating();

  // Give Windows time to return focus to the target app before Ctrl+V.
  await delay(160);

  try {
    await runClipboardScript("paste", hwnd);
    return { ok: true };
  } catch (error) {
    console.error("Could not paste the suggestion:", error);
    if (Notification.isSupported()) {
      new Notification({
        title: "Convo AI",
        body: "Could not paste automatically. The new text is on your clipboard. Press Ctrl+V.",
      }).show();
    }
    return {
      ok: false,
      error: "Could not replace the text. The suggestion is on your clipboard. Press Ctrl+V.",
    };
  }
});

// ---- App lifecycle ----

app.whenReady().then(() => {
  privacyOn = loadPrivacy();
  createMainWindow();

  shortcutRegistered = globalShortcut.register(SHORTCUT, () => {
    void triggerFloating();
  });
  if (!shortcutRegistered) {
    console.warn(`Could not register the ${SHORTCUT_LABEL} shortcut. Another app may use it.`);
  }

  app.on("activate", () => {
    if (!mainWindow) createMainWindow();
  });
});

app.on("before-quit", () => {
  isQuitting = true;
});

app.on("will-quit", () => {
  globalShortcut.unregisterAll();
});

app.on("window-all-closed", () => {
  if (process.platform !== "darwin") app.quit();
});
