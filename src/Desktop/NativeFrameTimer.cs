using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace MouseFeat
{
    // One unshared high-resolution timer per overlay. No busy wait or global timer changes.
    internal sealed class NativeFrameTimer : IDisposable
    {
        private const uint AllInput = 0x04FF, RawInput = 0x0400, InputAvailable = 4;
        private IntPtr timer;

        internal NativeFrameTimer()
        {
            // CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, available from Windows 10 1803.
            timer = CreateWaitableTimerEx(IntPtr.Zero, null, 2, 0x100002);
            if (timer == IntPtr.Zero) timer = CreateWaitableTimerEx(IntPtr.Zero, null, 0, 0x100002);
            if (timer == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        internal void WaitForMessage()
        {
            WaitCore(0, AllInput);
        }

        internal void Wait(double seconds, bool wakeOnInput)
        {
            long due = -Math.Max(1L, (long)(seconds * 10000000));
            if (!SetWaitableTimer(timer, ref due, 0, IntPtr.Zero, IntPtr.Zero, false))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            // While active, batch high-rate mouse reports until the next frame.
            WaitCore(1, wakeOnInput ? AllInput : AllInput & ~RawInput);
        }

        private void WaitCore(uint count, uint mask)
        {
            if (MsgWaitForMultipleObjectsEx(count, ref timer, uint.MaxValue, mask, InputAvailable) == uint.MaxValue)
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public void Dispose() { CloseHandle(timer); }

        [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] private static extern IntPtr CreateWaitableTimerEx(IntPtr attributes, string name, uint flags, uint access);
        [DllImport("kernel32", SetLastError = true)] private static extern bool SetWaitableTimer(IntPtr timer, ref long due, int period, IntPtr routine, IntPtr arg, bool resume);
        [DllImport("kernel32")] private static extern bool CloseHandle(IntPtr handle);
        [DllImport("user32", SetLastError = true)] private static extern uint MsgWaitForMultipleObjectsEx(uint count, ref IntPtr handles, uint milliseconds, uint mask, uint flags);
    }
}
