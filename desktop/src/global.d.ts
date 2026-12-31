export {};

declare global {
  interface FloatingState {
    text: string;
    error: string | null;
  }

  interface PrivacyInfo {
    privacyOn: boolean;
    shortcut: string;
    shortcutRegistered: boolean;
  }

  interface ReplaceResult {
    ok: boolean;
    error?: string;
  }

  interface ConvoBridge {
    privacy: {
      get: () => Promise<PrivacyInfo>;
      set: (on: boolean) => Promise<boolean>;
      onChanged: (callback: (on: boolean) => void) => () => void;
    };
    floating: {
      ready: () => Promise<FloatingState | null>;
      onState: (callback: (state: FloatingState) => void) => () => void;
      onReset: (callback: () => void) => () => void;
      copy: (value: string) => Promise<boolean>;
      replace: (value: string) => Promise<ReplaceResult>;
      close: () => void;
    };
  }

  interface Window {
    convo?: ConvoBridge;
  }
}
