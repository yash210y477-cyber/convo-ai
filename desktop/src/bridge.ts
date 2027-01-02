// Tauri bridge. It gives the same window.convo API that the Electron preload gave.
// The page code (App.tsx, Floating.tsx) does not change.

type Unlisten = () => void;

interface TauriGlobal {
  core: { invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T> };
  event: {
    listen: <T>(
      name: string,
      handler: (event: { payload: T }) => void,
    ) => Promise<Unlisten>;
  };
}

function listenEvent<T>(tauri: TauriGlobal, name: string, callback: (payload: T) => void): Unlisten {
  let unlisten: Unlisten | null = null;
  let stopped = false;
  void tauri.event
    .listen<T>(name, (event) => callback(event.payload))
    .then((off) => {
      if (stopped) off();
      else unlisten = off;
    });
  return () => {
    stopped = true;
    unlisten?.();
  };
}

const tauri = (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__;

if (!window.convo && tauri) {
  const invoke = tauri.core.invoke;
  window.convo = {
    privacy: {
      get: () => invoke("privacy_get"),
      set: (on) => invoke("privacy_set", { on }),
      onChanged: (callback) => listenEvent(tauri, "privacy:changed", callback),
    },
    floating: {
      ready: () => invoke("floating_ready"),
      onState: (callback) => listenEvent(tauri, "floating:state", callback),
      onReset: (callback) => listenEvent(tauri, "floating:reset", () => callback()),
      copy: (value) => invoke("floating_copy", { value }),
      replace: (value) => invoke("floating_replace", { value }),
      close: () => {
        void invoke("floating_close");
      },
    },
  };
}
