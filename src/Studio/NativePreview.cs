using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Media.Imaging;
using Microsoft.Win32.SafeHandles;

namespace MouseFeat
{
    // The DLL owns a Scene, never a reference to WPF memory. Each call draws
    // into the locked back buffer and finishes on the WPF dispatcher thread.
    internal sealed class NativePreview : SafeHandleZeroOrMinusOneIsInvalid
    {
        const string Dll="mousefeat_preview.dll";
        const DllImportSearchPath Location=DllImportSearchPath.AssemblyDirectory|DllImportSearchPath.System32;

        [StructLayout(LayoutKind.Sequential)]
        internal struct Frame
        {
            internal double Time, Delta, RigPhase;
            internal int X,Y,Live,Action,Size,Distance,Response,Sleep,Outline,Gestures,Clicks,Wheel,Down,Prop,Cat3D,BoostPercent,PortalClicks,Releases;
            // v4 appends the idle activity policy without changing the previous field offsets.
            internal int FreeMode,FreeDelay,FreeInterval,LookWeight,StretchWeight,GroomWeight,PlayWeight;
            // v5 extends the field list directly, starting in v4's alignment padding.
            internal int ArchWeight,BallWeight,LickWeight;
            // v7 appends the one-shot chase reactions after v6's 136 bytes.
            internal int ArrivalPounceWeight,ArrivalSpinWeight,ArrivalProbeWeight;
        }

        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern IntPtr mf_preview_new(byte[] json,int length,int mode);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern void mf_preview_free(IntPtr scene);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_frame_v9(NativePreview scene,IntPtr data,int w,int h,int stride,ref Frame frame,out Ink ink,int radius,out Guide guide,int focusWeight);

        [StructLayout(LayoutKind.Sequential)]
        internal struct Guide
        {
            internal double X,Y,Inner,Outer;
        }
        internal Guide LastGuide {get;private set;}

        [StructLayout(LayoutKind.Sequential)]
        internal struct Ink
        {
            internal int Left,Top,Right,Bottom;
            internal Int32Rect Union(Ink last)
            {
                int l=Math.Min(Left,last.Left), t=Math.Min(Top,last.Top);
                int r=Math.Max(Right,last.Right), b=Math.Max(Bottom,last.Bottom);
                return l<r && t<b?new Int32Rect(l,t,r-l,b-t):Int32Rect.Empty;
            }
        }
        Ink previous;
        WriteableBitmap previousTarget;
        internal void InvalidateSurface() {previousTarget=null;}

        // Keep the frame ABI compatible with the gallery and older callers.
        // Only the live stage forwards local mouse edges to the recognizer.
        [StructLayout(LayoutKind.Sequential)]
        internal struct Edge
        {
            internal uint Flags,Time;
            internal int X,Y;
        }
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_bindings_v1(NativePreview scene,byte[] json,int size,byte[] global,int bytes,int prop);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_input_v1(NativePreview scene,[In] Edge[] edges,int count,uint now,int x,int y,int wheel);
        string bindings;
        int boundProp;
        internal void BindEvents(string json,int prop=0)
        {
            // null leaves live interaction. An empty map inherits play.json.
            if(bindings==json && (json==null || boundProp==prop))return;
            byte[] data=json==null?null:Encoding.UTF8.GetBytes(json==""?"{}":json);
            byte[] global=null;
            if(json!=null) {
                string file=Path.Combine(Packs.Root,"play.json");
                try { if(File.Exists(file))global=Packs.ReadBytes(file,8192); }
                catch(IOException){} catch(InvalidDataException){} catch(UnauthorizedAccessException){}
            }
            if(mf_preview_bindings_v1(this,data,data==null?0:data.Length,global,global==null?0:global.Length,prop)!=1)
                throw new InvalidDataException("无法加载鼠标事件绑定。");
            bindings=json;
            boundProp=prop;
        }
        internal void Input(Edge[] edges,int count,uint now,int x,int y,int wheel)
        {
            if(mf_preview_input_v1(this,count==0?null:edges,count,now,x,y,wheel)!=1)
                throw new InvalidOperationException("预览鼠标输入参数错误。");
        }

        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_rig_v1(NativePreview scene,byte[] json,int size);
        string rig="";
        internal void Rig(string json)
        {
            json=json??"";
            if(json==rig)return;
            byte[] data=Encoding.UTF8.GetBytes(json);
            if(mf_preview_rig_v1(this,data,data.Length)!=1)throw new InvalidDataException("无法加载 3D 关键帧，请检查关节名称和角度范围。");
            rig=json;
        }

        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern IntPtr mf_glb_open_v1(byte[] data,int length,[Out] byte[] report,int capacity);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_glb_map_v1(NativePreview scene,byte[] mapping,int length);

        internal MeshAsset Catalog { get; private set; }
        internal NativePreview(byte[] glb) : base(true){OpenMesh(glb);}
        void OpenMesh(byte[] glb)
        {
            var report=new byte[256*1024];
            try {
                SetHandle(mf_glb_open_v1(glb,glb.Length,report,report.Length));
                Catalog=new MeshAsset(report);
                if(IsInvalid)throw new InvalidDataException("GLB 模型加载失败。");
            }
            catch(EntryPointNotFoundException ex){throw new IOException("需要新版 mousefeat_preview.dll，请完整解压同一个便携包。",ex);}
            catch(DllNotFoundException ex){throw new IOException("找不到 mousefeat_preview.dll，请完整解压便携包。",ex);}
            catch {Dispose();throw;}
        }
        internal void BindMesh(string mapping)
        {
            if(String.IsNullOrEmpty(mapping) || mapping.Length>65536)throw new InvalidDataException("模型需要有效的场景动作配置。");
            byte[] data=Encoding.UTF8.GetBytes(mapping);
            if(mf_glb_map_v1(this,data,data.Length)!=1)throw new InvalidDataException("请检查动作名称、朝向和绑定数量，或重新导入原始 GLB。");
        }

        internal NativePreview(Pet pet,int mode) : base(true)
        {
            if(mode==0 && pet.IsMesh) {
                OpenMesh(MeshAsset.Bytes(pet));
                try { BindMesh(pet.Mapping); } catch {Dispose();throw;}
                return;
            }
            byte[] bytes=mode==0?Encoding.UTF8.GetBytes(new JavaScriptSerializer{MaxJsonLength=17*1024*1024}.Serialize(pet)):new byte[]{0};
            try { SetHandle(mf_preview_new(bytes,bytes.Length,mode | (pet!=null && pet.FullCat?4:0))); }
            catch(DllNotFoundException ex) {throw new IOException("找不到工坊绘图库。请将新版 ZIP 完整解压，保留两个程序和 mousefeat_preview.dll。",ex);}
            if(IsInvalid)throw new InvalidDataException("无法初始化动画预览。");
        }
        protected override bool ReleaseHandle(){mf_preview_free(handle); return true;}

        internal double Draw(WriteableBitmap target, Frame frame,int radius=Options.DefaultQuietRadius,int focusWeight=Options.DefaultFocusWeight)
        {
            target.Lock();
            try {
                int w=target.PixelWidth,h=target.PixelHeight;
                Ink ink;
                Guide guide;
                int alpha=mf_preview_frame_v9(this,target.BackBuffer,w,h,target.BackBufferStride,ref frame,out ink,radius,out guide,focusWeight);
                if(alpha<0)throw new InvalidOperationException("预览画布参数不正确。");
                LastGuide=guide;
                // Erase the last silhouette too. A different renderer may
                // have used this bitmap between two native playback passes.
                var dirty=previousTarget==target?ink.Union(previous):new Int32Rect(0,0,w,h);
                if(!dirty.IsEmpty)target.AddDirtyRect(dirty);
                previous=ink;
                previousTarget=target;
                return alpha/255.0;
            } catch(EntryPointNotFoundException ex) {
                throw new IOException("工坊与绘图库版本不匹配。请完整解压同一版本的 ZIP，包含 mousefeat_preview.dll。",ex);
            } finally { target.Unlock(); }
        }
    }
}
