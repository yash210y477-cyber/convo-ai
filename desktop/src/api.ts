const API_BASE = "http://127.0.0.1:8787";

export type Provider = "auto" | "cloud" | "local";
export type Tone = "both" | "casual" | "professional";

export interface Suggestion {
  original: string;
  corrected: string;
  natural: string;
  professional: string;
  alternatives: string[];
  explanation: string;
  detected_tone: string;
}

export interface SuggestionCard {
  key: string;
  title: string;
  value: string;
}

// Main suggestions in display order. Remove empty and repeated ones.
export function suggestionCards(result: Suggestion): SuggestionCard[] {
  return [
    { key: "corrected", title: "Corrected", value: result.corrected },
    { key: "natural", title: "Natural", value: result.natural },
    { key: "professional", title: "Professional", value: result.professional },
  ].filter(
    (card, index, all) =>
      card.value.trim().length > 0 &&
      all.findIndex((other) => other.value === card.value) === index,
  );
}

export async function getSuggestions(
  text: string,
  tone: Tone,
  provider: Provider,
  signal?: AbortSignal,
): Promise<Suggestion> {
  const res = await fetch(`${API_BASE}/api/v1/suggest`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ text, tone, provider }),
    signal,
  });

  let data: unknown = null;
  try {
    data = await res.json();
  } catch {
    // Not JSON. Use the status code below.
  }

  if (!res.ok) {
    const message =
      (data as { error?: string } | null)?.error ?? `Request failed (${res.status})`;
    throw new Error(message);
  }

  return data as Suggestion;
}
