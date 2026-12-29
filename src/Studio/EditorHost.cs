using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Interop;

namespace MouseFeat
{
    // Only small notifications cross this boundary. Options and pets are written
    // atomically before Apply. No incoming message contains a path or pointer.
    internal static class EditorHost
    {
        const int Request=0x8000+42, Status=0x8000+43;
        [DllImport("user32.dll",CharSet=CharSet.Unicode)]
        static extern int GetClassName(IntPtr h,StringBuilder name,int max);
        [DllImport("user32.dll")]
        static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)]
        static extern bool PostMessage(IntPtr h,int msg,IntPtr wp,IntPtr lp);

        internal static void Run(IntPtr resident,bool? workspace)
        {
            int pid;
            var name=new StringBuilder(128);
            if(GetClassName(resident,name,name.Capacity)==0 || name.ToString()!="MouseFeat.Resident.2" ||
                GetWindowThreadProcessId(resident,out pid)==0) return;
            var app=new Application {ShutdownMode=ShutdownMode.OnExplicitShutdown};
            IntPtr handle=IntPtr.Zero;
            Action<int> send=code=>PostMessage(resident,Request,new IntPtr(code),handle);
            using(var parent=Process.GetProcessById(pid))
            using(var studio=new Studio(Program.Originals(),null,Packs.LoadOptions(),
                (pet,opt)=>send(4),()=>send(5),workspace))
            {
                var win=studio.Window;
                studio.Notify=send;
                bool exiting=false;
                Action stop=()=>{
                    if(exiting)return;
                    exiting=true;
                    app.Dispatcher.BeginInvoke(new Action(()=>app.Shutdown()));
                };
                // A plain tray or hotkey request only raises the current
                // editor. Explicit entry points navigate through Studio so
                // switching workspaces observes the same draft safeguards.
                Action<bool?> open=target=>{
                    if(exiting)return;
                    if(target.HasValue)studio.OpenWorkspace(target.Value);
                    studio.Show();
                };
                parent.Exited+=(s,e)=>app.Dispatcher.BeginInvoke(stop);
                parent.EnableRaisingEvents=true;
                win.SourceInitialized+=(s,e)=>{
                    handle=new WindowInteropHelper(win).Handle;
                    HwndSource.FromHwnd(handle).AddHook(delegate(IntPtr h,int msg,IntPtr wp,IntPtr lp,ref bool handled) {
                        if(msg!=Status)return IntPtr.Zero;
                        handled=true;
                        switch(wp.ToInt64())
                        {
                            case 0: case 1: studio.Status(wp!=IntPtr.Zero);break;
                            case 2:
                                long mode=lp.ToInt64();
                                if(mode==0 || mode==2 || mode==3)
                                    app.Dispatcher.BeginInvoke(new Action(()=>open(mode==0?(bool?)null:mode==3)));
                                break;
                            case 3: stop();break;
                        }
                        return IntPtr.Zero;
                    });
                    send(1);
                };
                win.MouseEnter+=(s,e)=>send(2);
                win.MouseLeave+=(s,e)=>send(3);
                win.IsVisibleChanged+=(s,e)=>{if(!win.IsVisible)stop();};
                // The constructor already created just the requested shelf.
                studio.Show();
                app.Run();
            }
        }
    }
}
