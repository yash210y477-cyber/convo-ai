const { contextBridge, ipcRenderer } = require("electron");

// Only small, named actions go to the page. No Node.js access.
contextBridge.exposeInMainWorld("convo", {
  privacy: {
    get: () => ipcRenderer.invoke("privacy:get"),
    set: (on) => ipcRenderer.invoke("privacy:set", on),
    onChanged: (callback) => {
      const listener = (_event, on) => callback(on);
      ipcRenderer.on("privacy:changed", listener);
      return () => ipcRenderer.removeListener("privacy:changed", listener);
    },
  },
  floating: {
    ready: () => ipcRenderer.invoke("floating:ready"),
    onState: (callback) => {
      const listener = (_event, state) => callback(state);
      ipcRenderer.on("floating:state", listener);
      return () => ipcRenderer.removeListener("floating:state", listener);
    },
    onReset: (callback) => {
      const listener = () => callback();
      ipcRenderer.on("floating:reset", listener);
      return () => ipcRenderer.removeListener("floating:reset", listener);
    },
    copy: (value) => ipcRenderer.invoke("floating:copy", value),
    replace: (value) => ipcRenderer.invoke("floating:replace", value),
    close: () => ipcRenderer.send("floating:close"),
  },
});
