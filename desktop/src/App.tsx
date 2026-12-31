import { useCallback, useEffect, useRef, useState } from "react";
import {
  getSettings,
  getSuggestions,
  suggestionCards,
  type Provider,
  type Settings,
  type Suggestion,
  type Tone,
} from "./api";

const DEBOUNCE_MS = 800;

export default function App() {
  const [text, setText] = useState("");
  const [tone, setTone] = useState<Tone>("both");
  const [provider, setProvider] = useState<Provider>("auto");
  const [autoSuggest, setAutoSuggest] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<Suggestion | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const [privacyOn, setPrivacyOn] = useState(true);
  const [shortcut, setShortcut] = useState({ keys: "Ctrl+Shift+E", ok: true });
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);

  const requestId = useRef(0);
  const abortRef = useRef<AbortController | null>(null);

  const run = useCallback(
    async (value: string, t: Tone, p: Provider) => {
      const trimmed = value.trim();
      if (trimmed.length < 3) {
        // Cancel an older request so a late answer does not come back.
        abortRef.current?.abort();
        requestId.current += 1;
        setLoading(false);
        setResult(null);
        setError(null);
        return;
      }

      // Drop the old request so typing does not cause a race.
      abortRef.current?.abort();
      const controller = new AbortController();
      abortRef.current = controller;
      const id = ++requestId.current;

      setLoading(true);
      setError(null);
      try {
        const answer = await getSuggestions(trimmed, t, p, controller.signal);
        if (id === requestId.current) setResult(answer);
      } catch (e) {
        if (controller.signal.aborted) return;
        if (id === requestId.current) {
          setResult(null);
          setError(e instanceof Error ? e.message : "Something went wrong");
        }
      } finally {
        if (id === requestId.current) setLoading(false);
      }
    },
    [],
  );

  // Load backend settings when the page opens.
  useEffect(() => {
    let active = true;
    void getSettings()
      .then((info) => {
        if (active) setSettings(info);
      })
      .catch((e) => {
        if (active) {
          setSettingsError(e instanceof Error ? e.message : "Could not load settings");
        }
      });
    return () => {
      active = false;
    };
  }, []);

  // Privacy switch and shortcut status come from the desktop app.
  useEffect(() => {
    const bridge = window.convo?.privacy;
    if (!bridge) return;
    let active = true;

    void bridge
      .get()
      .then((info) => {
        if (!active) return;
        setPrivacyOn(info.privacyOn);
        setShortcut({ keys: info.shortcut, ok: info.shortcutRegistered });
      })
      .catch(() => {});

    const off = bridge.onChanged((on) => {
      if (active) setPrivacyOn(on);
    });

    return () => {
      active = false;
      off();
    };
  }, []);

  async function changePrivacy(on: boolean) {
    setPrivacyOn(on);
    try {
      const saved = await window.convo?.privacy.set(on);
      if (typeof saved === "boolean") setPrivacyOn(saved);
    } catch {
      setPrivacyOn(!on);
    }
  }

  // Automatic suggestions: wait for a short typing pause.
  useEffect(() => {
    if (!autoSuggest) return;
    const timer = window.setTimeout(() => {
      void run(text, tone, provider);
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [text, tone, provider, autoSuggest, run]);

  async function copy(value: string, key: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(key);
      window.setTimeout(() => {
        setCopied((c) => (c === key ? null : c));
      }, 1500);
    } catch {
      setError("Could not copy. Select the text and copy it yourself.");
    }
  }

  const cards = result ? suggestionCards(result) : [];

  return (
    <div className="app">
      <header>
        <div className="brand">
          <span className="logo">C</span>
          <div>
            <h1>Convo AI</h1>
            <p>Communicate Better. Naturally.</p>
          </div>
        </div>
        <div className="controls">
          {settings && (
            <span className="pill" title={`${settings.cloud_base_url} | ${settings.ollama_url}`}>
              Cloud AI: {settings.cloud_configured ? "ready" : "not set"}
            </span>
          )}
          {settingsError && (
            <span className="pill" title={settingsError}>
              Backend: offline
            </span>
          )}
          <label>
            Provider
            <select
              value={provider}
              onChange={(e) => setProvider(e.target.value as Provider)}
            >
              <option value="auto">Auto</option>
              <option value="cloud">Cloud</option>
              <option value="local">Local (Ollama)</option>
            </select>
          </label>
          <label>
            Style
            <select value={tone} onChange={(e) => setTone(e.target.value as Tone)}>
              <option value="both">Both</option>
              <option value="casual">Casual</option>
              <option value="professional">Professional</option>
            </select>
          </label>
          <label className="toggle">
            <input
              type="checkbox"
              checked={autoSuggest}
              onChange={(e) => setAutoSuggest(e.target.checked)}
            />
            Auto-suggest
          </label>
          <label
            className="toggle privacy-toggle"
            title="When OFF, the shortcut is paused and Convo AI does not read selected text from other apps."
          >
            <input
              type="checkbox"
              checked={privacyOn}
              onChange={(e) => void changePrivacy(e.target.checked)}
            />
            Privacy: {privacyOn ? "ON" : "OFF"}
          </label>
        </div>
      </header>

      <main>
        <section className="editor">
          <label className="section-title" htmlFor="input">
            Write in your own English
          </label>
          <p className={`shortcut-hint ${privacyOn ? "" : "off"}`}>
            {privacyOn
              ? `In any app: select text and press ${shortcut.keys}. Convo AI reads your selection only when you press this shortcut.`
              : "Privacy is OFF. The shortcut is paused and Convo AI does not read selected text from other apps."}
            {!shortcut.ok && ` ${shortcut.keys} could not be registered. Another app may use it.`}
          </p>
          <textarea
            id="input"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                e.preventDefault();
                void run(text, tone, provider);
              }
            }}
            placeholder="Type your sentence here. Convo AI shows better English. Press Ctrl+Enter to ask now."
            spellCheck={false}
          />
          <div className="editor-footer">
            <span>{text.trim().length} characters</span>
            <button
              type="button"
              onClick={() => void run(text, tone, provider)}
              disabled={loading || text.trim().length < 3}
            >
              {loading ? "Thinking..." : "Improve now"}
            </button>
          </div>
        </section>

        <section className="results">
          <div className="section-title">Suggestions</div>

          {error && <div className="error">{error}</div>}

          {!error && !result && !loading && (
            <div className="empty">
              Suggestions appear here. Convo AI never replaces your text by itself.
              You choose what to copy.
            </div>
          )}

          {result && (
            <>
              <div className="meta">
                {result.detected_tone !== "neutral" && (
                  <span className="pill">Tone: {result.detected_tone}</span>
                )}
                {loading && <span className="pill">Updating...</span>}
              </div>

              {cards.map((card) => (
                <div className="card" key={card.key}>
                  <div className="card-head">
                    <span>{card.title}</span>
                    <button
                      type="button"
                      onClick={() => void copy(card.value, card.key)}
                    >
                      {copied === card.key ? "Copied" : "Copy"}
                    </button>
                  </div>
                  <p>{card.value}</p>
                </div>
              ))}

              {result.alternatives.length > 0 && (
                <div className="card">
                  <div className="card-head">
                    <span>More ways to say it</span>
                  </div>
                  <ul className="alternatives">
                    {result.alternatives.map((alt, i) => (
                      <li key={i}>
                        <span>{alt}</span>
                        <button
                          type="button"
                          onClick={() => void copy(alt, `alt-${i}`)}
                        >
                          {copied === `alt-${i}` ? "Copied" : "Copy"}
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              )}

              {result.explanation && (
                <div className="card explain">
                  <div className="card-head">
                    <span>Why?</span>
                  </div>
                  <p>{result.explanation}</p>
                </div>
              )}
            </>
          )}
        </section>
      </main>
    </div>
  );
}
