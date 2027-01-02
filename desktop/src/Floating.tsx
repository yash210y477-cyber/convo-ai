import { useCallback, useEffect, useRef, useState } from "react";
import {
  getSuggestions,
  suggestionCards,
  type Provider,
  type Suggestion,
  type Tone,
} from "./api";

const bridge = window.convo;

export default function Floating() {
  const [text, setText] = useState("");
  const [captureError, setCaptureError] = useState<string | null>(null);
  const [tone, setTone] = useState<Tone>("both");
  const [provider, setProvider] = useState<Provider>("auto");
  const [privacyOn, setPrivacyOn] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<Suggestion | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [replacing, setReplacing] = useState(false);

  const requestId = useRef(0);
  const abortRef = useRef<AbortController | null>(null);
  const toneRef = useRef<Tone>(tone);
  const providerRef = useRef<Provider>(provider);
  toneRef.current = tone;
  providerRef.current = provider;

  const reset = useCallback(() => {
    abortRef.current?.abort();
    requestId.current += 1;
    setText("");
    setCaptureError(null);
    setResult(null);
    setError(null);
    setLoading(false);
    setCopied(null);
    setActionError(null);
    setReplacing(false);
  }, []);

  const run = useCallback(async (value: string, t: Tone, p: Provider) => {
    const trimmed = value.trim();
    if (!trimmed) return;

    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;
    const id = ++requestId.current;

    setLoading(true);
    setError(null);
    setResult(null);
    setCopied(null);
    setActionError(null);

    try {
      const answer = await getSuggestions(trimmed, t, p, controller.signal);
      if (id === requestId.current) setResult(answer);
    } catch (e) {
      if (controller.signal.aborted) return;
      if (id === requestId.current) {
        setResult(null);
        setError(e instanceof Error ? e.message : "Something went wrong.");
      }
    } finally {
      if (id === requestId.current) setLoading(false);
    }
  }, []);

  const handleState = useCallback(
    (state: FloatingState) => {
      reset();
      setText(state.text);
      setCaptureError(state.error);
      if (state.text.trim() && !state.error) {
        void run(state.text, toneRef.current, providerRef.current);
      }
    },
    [reset, run],
  );

  // Esc closes the popup.
  useEffect(() => {
    if (!bridge) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") bridge?.floating.close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (!bridge) return;
    let active = true;

    const offState = bridge.floating.onState((state) => {
      if (active) handleState(state);
    });
    const offReset = bridge.floating.onReset(() => {
      if (active) reset();
    });

    void bridge.floating.ready().then((state) => {
      if (active && state) handleState(state);
    });

    void bridge.privacy
      .get()
      .then((info) => {
        if (active) setPrivacyOn(info.privacyOn);
      })
      .catch(() => {});

    const offPrivacy = bridge.privacy.onChanged((on) => {
      if (active) setPrivacyOn(on);
    });

    return () => {
      active = false;
      offState();
      offReset();
      offPrivacy();
    };
  }, [handleState, reset]);

  function changeTone(next: Tone) {
    setTone(next);
    if (text.trim() && !captureError) void run(text, next, provider);
  }

  function changeProvider(next: Provider) {
    setProvider(next);
    if (text.trim() && !captureError) void run(text, tone, next);
  }

  async function changePrivacy(on: boolean) {
    if (!bridge) return;
    setPrivacyOn(on);
    try {
      const saved = await bridge.privacy.set(on);
      setPrivacyOn(saved);
    } catch {
      setPrivacyOn(!on);
    }
  }

  async function copy(value: string, key: string) {
    if (!bridge) return;
    setActionError(null);
    try {
      await bridge.floating.copy(value);
      setCopied(key);
      window.setTimeout(() => {
        setCopied((current) => (current === key ? null : current));
      }, 1500);
    } catch (e) {
      setActionError(e instanceof Error ? e.message : "Could not copy the suggestion.");
    }
  }

  async function replace(value: string) {
    if (!bridge) return;
    setActionError(null);
    setReplacing(true);
    try {
      const res = await bridge.floating.replace(value);
      if (!res.ok) {
        setActionError(res.error ?? "Could not replace the text.");
        setReplacing(false);
      }
    } catch (e) {
      setActionError(e instanceof Error ? e.message : "Could not replace the text.");
      setReplacing(false);
    }
  }

  const cards = result ? suggestionCards(result) : [];

  return (
    <div className="float">
      <div className="float-top">
        <div className="float-brand">
          <span className="logo small">C</span>
          <span>Convo AI</span>
        </div>
        <div className="float-top-actions">
          <label className="privacy-switch" title="When OFF, Convo AI does not read selected text.">
            <input
              type="checkbox"
              checked={privacyOn}
              onChange={(e) => void changePrivacy(e.target.checked)}
            />
            Privacy {privacyOn ? "ON" : "OFF"}
          </label>
          <button
            type="button"
            className="icon-button"
            aria-label="Close"
            title="Close (Esc)"
            onClick={() => bridge?.floating.close()}
          >
            ×
          </button>
        </div>
      </div>

      <div className="float-controls">
        <label>
          Style
          <select value={tone} onChange={(e) => changeTone(e.target.value as Tone)}>
            <option value="both">Both</option>
            <option value="casual">Casual</option>
            <option value="professional">Professional</option>
          </select>
        </label>
        <label>
          AI
          <select value={provider} onChange={(e) => changeProvider(e.target.value as Provider)}>
            <option value="auto">Auto</option>
            <option value="cloud">Cloud</option>
            <option value="local">Local (Ollama)</option>
          </select>
        </label>
      </div>

      <div className="float-body">
        {!privacyOn && (
          <div className="empty">Privacy is OFF. The shortcut is paused and no text is read.</div>
        )}

        {privacyOn && captureError && (
          <div className="empty">
            <p className="float-message">{captureError}</p>
          </div>
        )}

        {privacyOn && !captureError && text && (
          <>
            <div className="float-original">
              <span className="float-label">Selected text</span>
              <p>{text}</p>
            </div>

            {loading && <div className="empty">Thinking... Your suggestion will appear here.</div>}

            {error && <div className="error">{error}</div>}

            {actionError && <div className="error">{actionError}</div>}

            {result && (
              <>
                {cards.map((card) => (
                  <div className="card" key={card.key}>
                    <div className="card-head">
                      <span>{card.title}</span>
                    </div>
                    <p>{card.value}</p>
                    <div className="card-actions">
                      <button
                        type="button"
                        onClick={() => void copy(card.value, card.key)}
                        disabled={replacing}
                      >
                        {copied === card.key ? "Copied" : "Copy"}
                      </button>
                      <button
                        type="button"
                        className="btn-replace"
                        onClick={() => void replace(card.value)}
                        disabled={replacing}
                      >
                        {replacing ? "Replacing..." : "Replace"}
                      </button>
                    </div>
                  </div>
                ))}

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
          </>
        )}
      </div>

      <div className="float-footer">
        {captureError ? "Press Esc to close." : "Copy puts the text on your clipboard. Replace puts it back in your app."}
      </div>
    </div>
  );
}
