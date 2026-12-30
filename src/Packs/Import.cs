using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Drawing;
using System.Drawing.Imaging;
using System.Reflection;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    internal static class Import
    {
        public static byte[] Resource(string name)
        {
            using(var input=Assembly.GetExecutingAssembly().GetManifestResourceStream(name))
            {
                if(input==null) throw new FileNotFoundException("缺少内嵌资源 "+name);
                using(var r=new BinaryReader(input)) return r.ReadBytes((int)input.Length);
            }
        }

        internal static Pet FromBytes(byte[] bytes)
        {
            Pet p=Packs.BuiltIns()[0];
            p.Name=Clips.Check(bytes);
            p.Animation=Convert.ToBase64String(bytes);
            return p;
        }
        public static Pet Bird() { return FromBytes(Resource("Bird.zip")); }
        public static byte[] RenamedZip(Pet p)
        {
            byte[] input=Convert.FromBase64String(p.Animation);
            using(var output=new MemoryStream())
            {
                using(var to=new ZipArchive(output,ZipArchiveMode.Create,true))
                using(var from=new ZipArchive(new MemoryStream(input),ZipArchiveMode.Read))
                    foreach(var item in from.Entries)
                    {
                        if(item.Name.Length==0)continue;
                        byte[] bytes;
                        using(var r=new BinaryReader(item.Open())) bytes=r.ReadBytes((int)item.Length);
                        if(item.Name=="pet.json")
                        {
                            var js=new JavaScriptSerializer();
                            var obj=(System.Collections.Generic.IDictionary<string,object>)js.DeserializeObject(Encoding.UTF8.GetString(bytes).TrimStart('\uFEFF'));
                            obj["name"]=p.Name;
                            bytes=Encoding.UTF8.GetBytes(js.Serialize(obj));
                        }
                        Add(to,item.Name,bytes);
                    }
                var result=output.ToArray();
                Clips.Check(result);
                return result;
            }
        }
        public static Pet Load(string path)
        {
            if(Directory.Exists(path)) {
                path=Path.Combine(path,"pet.json");
                if(!File.Exists(path)) throw new InvalidDataException("这个文件夹缺少 pet.json。导入 Aseprite 时请拖入精灵表 JSON。");
            }
            switch(Path.GetExtension(path).ToLowerInvariant())
            {
                case ".glb": return MeshAsset.Import(Packs.ReadBytes(path,MeshAsset.Limit),Path.GetFileNameWithoutExtension(path));
                case ".blend": case ".gltf": throw new InvalidDataException("请先在 Blender 导出 glTF 2.0，格式选择 glTF 二进制 (.glb)，并勾选动画。");
                case ".zip": return Packs.FromZip(path);
                case ".json":
                    // pet.json may itself be a sprite sheet export. Convert
                    // tagged atlases before resolving ordinary folder packs.
                    byte[] converted;
                    if(AsepriteAtlas.TryConvert(path,out converted)) return FromBytes(converted);
                    if(Path.GetFileName(path).Equals("pet.json",StringComparison.OrdinalIgnoreCase))
                        return Folder(Path.GetDirectoryName(Path.GetFullPath(path)));
                    return Packs.Read(path);
                case ".png": return Packs.FromPng(path);
                default: throw new InvalidDataException("请选择 GLB、ZIP、PNG、宠物 JSON、Aseprite 精灵表 JSON 或动画文件夹。");
            }
        }

        static byte[] Limited(string path,int max)
        {
            using(var file=File.OpenRead(path))
            {
                if(file.Length>max) throw new InvalidDataException(Path.GetFileName(path)+" 太大。");
                using(var reader=new BinaryReader(file)) return reader.ReadBytes((int)file.Length);
            }
        }
        internal static void Add(ZipArchive archive,string name,byte[] bytes)
        {
            using(var file=archive.CreateEntry(name,CompressionLevel.Fastest).Open())
                file.Write(bytes,0,bytes.Length);
        }
        static byte[] Sequence(string dir,int cell)
        {
            string[] files=Directory.EnumerateFiles(dir,"*.png").Take(33).OrderBy(n=>n,StringComparer.OrdinalIgnoreCase).ToArray();
            if(files.Length==0 || files.Length>32 || files.Length*cell>8192)
                throw new InvalidDataException("每个动作文件夹需要 1–32 张 PNG，合计宽度不超过 8192 像素。");
            using(var sheet=new Bitmap(files.Length*cell,cell,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(sheet))
            using(var png=new MemoryStream())
            {
                for(int i=0;i<files.Length;i++)
                {
                    try
                    {
                        using(var frame=Sticker.Sheet(Limited(files[i],6*1024*1024),cell,cell))
                            g.DrawImageUnscaled(frame,i*cell,0);
                    }
                    catch(InvalidDataException ex) { throw new InvalidDataException(Path.GetFileName(files[i])+"  "+ex.Message); }
                }
                sheet.Save(png,ImageFormat.Png);
                return png.ToArray();
            }
        }
        static Pet Folder(string dir)
        {
            string path=Path.Combine(dir,"pet.json");
            byte[] config=Limited(path,16384);
            var json=Encoding.UTF8.GetString(config).TrimStart('\uFEFF');
            var meta=new JavaScriptSerializer{RecursionLimit=5}.DeserializeObject(json) as System.Collections.Generic.IDictionary<string,object>;
            if(meta==null) throw new InvalidDataException("请检查 pet.json。");
            int cell=meta.ContainsKey("cell") ? Convert.ToInt32(meta["cell"]) : 128;
            if(cell<32 || cell>512) throw new InvalidDataException("cell 应为 32–512 像素。");
            using(var stream=new MemoryStream())
            {
                using(var archive=new ZipArchive(stream,ZipArchiveMode.Create,true))
                {
                    Add(archive,"pet.json",config);
                    // Never resolve untrusted paths. Extra strips must be
                    // declared, and follow the same flat filename grammar.
                    var custom=meta.ContainsKey("actions")?meta["actions"] as System.Collections.Generic.IDictionary<string,object>:null;
                    if(custom!=null && custom.Count>FrameSlots.Limit+Clips.AllStates.Length)
                        throw new InvalidDataException("请精简动作声明，一个作品最多支持 48 张帧条。");
                    var keys=custom==null ? Clips.AllStates : Clips.AllStates.Union(custom.Keys.Where(FrameSlots.Valid));
                    int count=0;
                    foreach(string key in keys)
                    {
                        string folder=Path.Combine(dir,key), sheet=folder+".png";
                        bool frames=Directory.Exists(folder);
                        if(frames && File.Exists(sheet)) throw new InvalidDataException(key+" 同时有帧条和序列，请只保留一种。");
                        if(!frames && !File.Exists(sheet)) continue;
                        if(++count>FrameSlots.Limit)throw new InvalidDataException("一个作品最多支持 48 张帧条。");
                        byte[] png=frames ? Sequence(folder,cell) : Limited(sheet,6*1024*1024);
                        Add(archive,key+".png",png);
                        if(stream.Length>12*1024*1024) throw new InvalidDataException("动画压缩后超过 12 MiB，建议降低单帧尺寸。");
                    }
                }
                return FromBytes(stream.ToArray());
            }
        }

        public static string ExportKit(string parent,bool? is3D=null)
        {
            string title=is3D==null?"MouseFeat 动画模板":is3D.Value?"MouseFeat 3D 模板":"MouseFeat 2D 模板";
            string dir=Path.Combine(parent,title);
            for(int n=2;Directory.Exists(dir);n++) dir=Path.Combine(parent,title+" "+n);
            Directory.CreateDirectory(dir);
            foreach(string key in Assembly.GetExecutingAssembly().GetManifestResourceNames().Where(k=>k.StartsWith("kit/")))
            {
                bool model=key.StartsWith("kit/templates/blender/") || key.StartsWith("kit/examples/dog/") ||
                    key=="kit/examples/cat-3d.pet.json" || key=="kit/docs/MODELS.md" || key.EndsWith(".rig.json",StringComparison.Ordinal);
                bool shared=key=="kit/templates/model-spec.json" || key=="kit/templates/action-book.json" ||
                    key=="kit/docs/FELINE.md" || key=="kit/docs/STUDIO.md" || key=="kit/docs/COAT.md" ||
                    key=="kit/docs/quiet-zone.png" || key=="kit/docs/coat-editor.png" || key=="kit/docs/BINDINGS.md" ||
                    key=="kit/docs/AI.md" || key.StartsWith("kit/docs/studio-",StringComparison.Ordinal) ||
                    key=="kit/docs/EDITORS.md" || key=="kit/docs/rig-edit.png";
                if(is3D.HasValue && !shared && is3D.Value!=model)continue;
                string name=Path.Combine(dir,key.Substring(4));
                Directory.CreateDirectory(Path.GetDirectoryName(name));
                File.WriteAllBytes(name,Resource(key));
            }
            if(is3D!=true)File.WriteAllBytes(Path.Combine(dir,"蓝羽.zip"),Resource("Bird.zip"));
            return dir;
        }
    }
}
