// Copy icon, version and DPI manifest from the editor using the system PE APIs.
// Keeps the GNU and MSVC builds identical without adding an rc.exe dependency.
using System;
using System.IO;
using System.ComponentModel;
using System.Runtime.InteropServices;
internal static class StampNative
{
    delegate bool Visit(IntPtr module,IntPtr type,IntPtr name,IntPtr state);
    const CharSet Wide=CharSet.Unicode;
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern IntPtr LoadLibraryEx(string path,IntPtr file,uint flags);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern bool EnumResourceNames(IntPtr module,IntPtr type,Visit callback,IntPtr state);
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern IntPtr FindResource(IntPtr module,IntPtr name,IntPtr type);
    [DllImport("kernel32",SetLastError=true)] static extern uint SizeofResource(IntPtr module,IntPtr resource);
    [DllImport("kernel32",SetLastError=true)] static extern IntPtr LoadResource(IntPtr module,IntPtr resource);
    [DllImport("kernel32",SetLastError=true)] static extern IntPtr LockResource(IntPtr handle);
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern IntPtr BeginUpdateResource(string path,bool clear);
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern bool UpdateResource(IntPtr update,IntPtr type,IntPtr name,ushort lang,IntPtr data,uint size);
    [DllImport("kernel32",SetLastError=true,CharSet=Wide)] static extern bool EndUpdateResource(IntPtr update,bool discard);

    static void Check(bool ok) { if(!ok)throw new Win32Exception(Marshal.GetLastWin32Error()); }
    static void Main(string[] args)
    {
        IntPtr src=LoadLibraryEx(Path.GetFullPath(args[0]),IntPtr.Zero,2);
        Check(src!=IntPtr.Zero);
        try
        {
            var dst=BeginUpdateResource(Path.GetFullPath(args[1]),false);
            Check(dst!=IntPtr.Zero);
            bool success=false;
            try
            {
                foreach(int kind in new[]{3,14,16,24})
                {
                    Visit copy=(module,type,name,unused)=>{
                        var item=FindResource(module,name,type);
                        uint bytes=SizeofResource(module,item);
                        var data=LockResource(LoadResource(module,item));
                        return bytes!=0 && data!=IntPtr.Zero && UpdateResource(dst,type,kind==14 ? (IntPtr)1 : name,0,data,bytes);
                    };
                    Check(EnumResourceNames(src,(IntPtr)kind,copy,IntPtr.Zero));
                }
                success=true;
            }
            finally { Check(EndUpdateResource(dst,!success)); }
        }
        finally { FreeLibrary(src); }
    }
}
