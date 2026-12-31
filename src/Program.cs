using System;
using System.IO;
using System.Reflection;
using Forms=System.Windows.Forms;
#if !WORKSHOP_2D && !WORKSHOP_3D
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Threading;
#endif

[assembly: AssemblyTitle("MouseFeat")]
#if WORKSHOP_2D
[assembly: AssemblyDescription("2D 桌宠工坊")]
#elif WORKSHOP_3D
[assembly: AssemblyDescription("3D 桌宠工坊")]
#else
[assembly: AssemblyDescription("桌宠工坊")]
#endif
[assembly: AssemblyVersion("0.15.0.0")]

namespace MouseFeat
{
    internal static class Program
    {
        // Two tiny direct entry points share the same resident, editor and
        // assets. The launchers exit immediately and never install input hooks.
        static void StartResident(string flag)
        {
            var dir=AppDomain.CurrentDomain.BaseDirectory;
            using(System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(
                Path.Combine(dir,"MouseFeat.exe"),flag) {UseShellExecute=false,WorkingDirectory=dir})) {}
        }

#if WORKSHOP_2D || WORKSHOP_3D
        [STAThread] public static void Main()
        {
            try {
#if WORKSHOP_2D
                StartResident("--2d");
#else
                StartResident("--3d");
#endif
            }
            catch(Exception ex) {
                Forms.MessageBox.Show("请将便携包完整解压到同一目录。\n"+ex.GetBaseException().Message,
                    "MouseFeat",Forms.MessageBoxButtons.OK,Forms.MessageBoxIcon.Warning);
            }
        }
#else
        [STAThread] public static void Main(string[] args)
        {
            try
            {
                long parent;
                string flag=args.LastOrDefault(s=>s=="--2d" || s=="--3d");
                if((args.Length==2 || (args.Length==3 && flag==args[2])) &&
                    args[0]=="--editor" && long.TryParse(args[1],out parent))
                {
                    EditorHost.Run(new IntPtr(parent),flag==null?(bool?)null:flag=="--3d");
                    return;
                }
                var resident=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"MouseFeat.exe");
                if(File.Exists(resident) && !String.Equals(Assembly.GetExecutingAssembly().Location,resident,StringComparison.OrdinalIgnoreCase))
                {
                    StartResident(flag??"");
                    return;
                }
                bool first;
                using(var signal=new EventWaitHandle(false,EventResetMode.AutoReset,@"Local\MouseFeat.Open.1",out first))
                {
                    if(!first) {signal.Set();return;}
                    var app=new Application { ShutdownMode=ShutdownMode.OnExplicitShutdown };
                    Run(app,signal,args,false);
                }
            }
            catch(Exception ex)
            {
                MessageBox.Show(ex.GetBaseException().Message,"MouseFeat",MessageBoxButton.OK,MessageBoxImage.Warning);
            }
        }
        internal static Pet[] Originals()
        {
            return Packs.BuiltIns().Concat(new[]{Import.Bird()}).ToArray();
        }
        internal static void Run(Application app,EventWaitHandle signal,string[] args,bool smoke)
        {
            var original=Originals();
            var personal=Packs.Custom().Where(p=>!original.Any(q=>String.Equals(q.Name,p.Name,StringComparison.OrdinalIgnoreCase))).ToArray();
            var opt=Packs.LoadOptions();
            var entry=opt.FullCat ? Packs.FullCatPet() :
                original.Concat(personal).FirstOrDefault(p=>p.Name==opt.Selected)??original[0];
            using(var companion=new Companion(entry,opt))
            using(var icon=System.Drawing.Icon.ExtractAssociatedIcon(Assembly.GetExecutingAssembly().Location))
            using(var tray=new Forms.NotifyIcon{Icon=icon,Text="MouseFeat · 双击打开桌宠工坊"})
            using(var menu=new Forms.ContextMenuStrip())
            {
                bool paused=smoke;
                Studio studio=null;
                var pause=new Forms.ToolStripMenuItem("暂停跟随");
                Action update=()=>{
                    companion.SetVisible(!paused && !studio.Over);
                    pause.Text=paused?"恢复跟随":"暂停跟随";
                    studio.Status(paused);
                };
                Action toggle=()=>{paused=!paused;update();};
                using(studio=new Studio(original,personal,opt,(pet,o)=>{
                    companion.Select(pet,o);paused=false;update();
                },toggle))
                {
                    menu.Items.Add("打开桌宠工坊",null,(s,e)=>studio.Show());
                    pause.Click+=(s,e)=>toggle();
                    menu.Items.Add(pause);
                    menu.Items.Add(new Forms.ToolStripSeparator());
                    menu.Items.Add("退出 MouseFeat",null,(s,e)=>app.Shutdown());
                    tray.ContextMenuStrip=menu;
                    tray.MouseDoubleClick+=(s,e)=>{if(e.Button==Forms.MouseButtons.Left)studio.Show();};
                    tray.Visible=!smoke;
                    studio.Window.MouseEnter+=(s,e)=>update();
                    studio.Window.MouseLeave+=(s,e)=>update();
                    studio.Window.IsVisibleChanged+=(s,e)=>update();
                    var check=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(250)};
                    check.Tick+=(s,e)=>{
                        if(signal.WaitOne(0))studio.Show();
                        if(companion.Error!=null)
                        {
                            check.Stop();
                            MessageBox.Show("桌宠绘制停止。\n"+companion.Error.Message,"MouseFeat");
                            app.Shutdown(1);
                        }
                    };
                    if(smoke)
                    {
                        studio.Window.ShowActivated=false;
                        studio.Window.ShowInTaskbar=false;
                        studio.Window.Opacity=0;
                        studio.Window.IsHitTestVisible=false;
                        studio.Window.WindowStartupLocation=WindowStartupLocation.Manual;
                        studio.Window.Left=-32000; studio.Window.Top=-32000;
                        update();
                        studio.Window.Show();
                        int cycles=0;
                        check.Tick+=(s,e)=>{
                            if(++cycles==1)studio.Window.Close();
                            if(cycles==2)studio.Window.Show();
                            if(cycles>=3)app.Shutdown();
                        };
                    }
                    companion.Start();
                    check.Start();
                    if(!smoke && !args.Contains("--tray"))studio.Show();
                    app.Run();
                    check.Stop();
                    tray.Visible=false;
                }
            }
        }
#endif
    }
}
