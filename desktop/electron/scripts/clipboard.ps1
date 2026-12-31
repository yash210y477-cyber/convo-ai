param(
  [Parameter(Mandatory = $true)]
  [ValidateSet("copy", "paste")]
  [string]$Action,
  [string]$Hwnd = ""
)

$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;

public static class ConvoKeys {
  [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();

  public static void SendCtrl(byte key) {
    keybd_event(0x11, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(25);
    keybd_event(key, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(35);
    keybd_event(key, 0, 2, UIntPtr.Zero);
    System.Threading.Thread.Sleep(15);
    keybd_event(0x11, 0, 2, UIntPtr.Zero);
  }

  public static void Focus(IntPtr target) {
    IntPtr fg = GetForegroundWindow();
    uint pid;
    uint fgThread = GetWindowThreadProcessId(fg, out pid);
    uint me = GetCurrentThreadId();
    AttachThreadInput(me, fgThread, true);
    ShowWindow(target, 9);
    SetForegroundWindow(target);
    BringWindowToTop(target);
    AttachThreadInput(me, fgThread, false);
  }
}
"@

if ($Action -eq "copy") {
  # This runs before the popup opens, so the foreground window is the target app.
  $target = [ConvoKeys]::GetForegroundWindow()
  Start-Sleep -Milliseconds 40
  [ConvoKeys]::SendCtrl(0x43)
  [Console]::Out.Write($target.ToInt64())
}
elseif ($Action -eq "paste") {
  if ($Hwnd -ne "") {
    $target = [IntPtr][Int64]$Hwnd
    [ConvoKeys]::Focus($target)
    Start-Sleep -Milliseconds 140
  }
  [ConvoKeys]::SendCtrl(0x56)
}
