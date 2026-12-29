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
            internal double Time, Delta;
            internal int X,Y,Live,Action,Size,Distance,Response,Sleep,Outline,Gestures,Clicks,Wheel,Down,Prop,Cat3D;
        }

        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern IntPtr mf_preview_new(byte[] json,int length,int mode);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern void mf_preview_free(IntPtr scene);
        [DefaultDllImportSearchPaths(Location)]
        [DllImport(Dll,CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_frame_v2(NativePreview scene,IntPtr data,int w,int h,int stride,ref Frame frame);

        internal NativePreview(Pet pet,int mode) : base(true)
        {
            byte[] bytes=mode==0?Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(pet)):new byte[]{0};
            try { SetHandle(mf_preview_new(bytes,bytes.Length,mode)); }
            catch(DllNotFoundException ex) {throw new IOException("找不到工坊绘图库。请将新版 ZIP 完整解压，保留两个程序和 mousefeat_preview.dll。",ex);}
            if(IsInvalid)throw new InvalidDataException("无法初始化动画预览。");
        }
        protected override bool ReleaseHandle(){mf_preview_free(handle); return true;}

        internal double Draw(WriteableBitmap target, Frame frame)
        {
            target.Lock();
            try {
                int w=target.PixelWidth,h=target.PixelHeight;
                int alpha=mf_preview_frame_v2(this,target.BackBuffer,w,h,target.BackBufferStride,ref frame);
                if(alpha<0)throw new InvalidOperationException("预览画布参数不正确。");
                target.AddDirtyRect(new Int32Rect(0,0,w,h));
                return alpha/255.0;
            } catch(EntryPointNotFoundException ex) {
                throw new IOException("工坊与绘图库版本不匹配。请完整解压同一版本的 ZIP，包含 mousefeat_preview.dll。",ex);
            } finally { target.Unlock(); }
        }
    }
}
