using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // The PNG bank is immutable when remapping. Slots always reference
    // physical strip names, never other slots. A one-action export is also
    // a valid independent v1 animation pack with its strip named idle.png.
    internal static class FrameSlots
    {
        internal const int Limit=48;
        const int ZipLimit=12*1024*1024, PngLimit=6*1024*1024;
        internal static bool Valid(string key)
        {
            return key!=null && Regex.IsMatch(key,@"\A[A-Za-z][A-Za-z0-9_-]{0,47}\z") &&
                !Regex.IsMatch(key,@"\A(?:con|prn|aux|nul|com[0-9]|lpt[0-9])\z",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
        }

        // The list panel may query all 15 slots at once. Index the manifest
        // only once per immutable Animation string, without retaining pixels.
        sealed class Index
        {
            internal string Animation;
            internal string[] Names;
            internal readonly Dictionary<string,string> Map=new Dictionary<string,string>();
        }
        static readonly ConditionalWeakTable<Pet,Index> Indexes=new ConditionalWeakTable<Pet,Index>();
        static Index Lookup(Pet p)
        {
            if(p==null || String.IsNullOrEmpty(p.Animation))throw new InvalidDataException("请先选择帧动画。");
            Index current;
            if(Indexes.TryGetValue(p,out current) && Object.ReferenceEquals(current.Animation,p.Animation))return current;
            var item=new Index{Animation=p.Animation};
            using(var zip=Open(Decode(p))){
                var fields=ReadManifest(zip);
                var names=zip.Entries.Where(e=>e.Name.EndsWith(".png",StringComparison.Ordinal))
                    .Select(e=>e.Name.Substring(0,e.Name.Length-4)).ToArray();
                item.Names=Clips.AllStates.Where(names.Contains)
                    .Concat(names.Except(Clips.AllStates).OrderBy(k=>k,StringComparer.Ordinal)).ToArray();
                if(fields.ContainsKey("slots"))
                    foreach(var pair in (IDictionary<string,object>)fields["slots"])
                        item.Map.Add(pair.Key,(string)pair.Value);
            }
            Indexes.Remove(p);
            Indexes.Add(p,item);
            return item;
        }
        internal static string[] Sources(Pet p){return (string[])Lookup(p).Names.Clone();}
        internal static Dictionary<string,string> Slots(Pet p){return new Dictionary<string,string>(Lookup(p).Map);}
        internal static string Source(Pet p,string slot)
        {
            string source;
            return Lookup(p).Map.TryGetValue(slot,out source)?source:"";
        }
        internal static string Resolved(Pet p,string slot)
        {
            var index=Lookup(p);
            Func<string,string> direct=key=>index.Map.ContainsKey(key)?index.Map[key]:index.Names.Contains(key)?key:null;
            string result=direct(slot);
            if(result!=null)return result;
            if(slot=="boost" && direct("chase")!=null)return direct("chase");
            if(slot=="boost" || slot=="chase")return Resolved(p,"run");
            if((slot=="run" || slot=="drag") && direct("walk")!=null)return direct("walk");
            return direct("idle");
        }

        static byte[] Decode(Pet p)
        {
            if(String.IsNullOrEmpty(p.Animation) || p.Animation.Length>16*1024*1024)
                throw new InvalidDataException("帧动画 ZIP 上限为 12 MiB。");
            return Convert.FromBase64String(p.Animation);
        }
        static ZipArchive Open(byte[] data)
        {
            return new ZipArchive(new MemoryStream(data,false),ZipArchiveMode.Read);
        }
        static byte[] ReadEntry(ZipArchive zip,string name,int limit)
        {
            var entry=zip.Entries.SingleOrDefault(e=>e.Name==name);
            if(entry==null || entry.Length>limit)throw new InvalidDataException("找不到有效的 "+name);
            int length=(int)entry.Length;
            using(var reader=new BinaryReader(entry.Open())){
                byte[] bytes=reader.ReadBytes(length+1);
                if(bytes.Length!=length)throw new InvalidDataException(name+" 长度有误。");
                return bytes;
            }
        }
        static IDictionary<string,object> ReadManifest(ZipArchive zip)
        {
            string text=new UTF8Encoding(false,true).GetString(ReadEntry(zip,"pet.json",16384)).TrimStart('\uFEFF');
            return (IDictionary<string,object>)new JavaScriptSerializer{RecursionLimit=5}.DeserializeObject(text);
        }
        static int Int(IDictionary<string,object> map,string key,int fallback)
        {
            return map.ContainsKey(key)?(int)map[key]:fallback;
        }
        static void WriteManifest(ZipArchive zip,IDictionary<string,object> fields,string path="pet.json")
        {
            byte[] json=Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(fields));
            if(json.Length>16384)throw new InvalidDataException("pet.json 超过 16 KiB。");
            Import.Add(zip,path,json);
        }
        static int Fps(IDictionary<string,object> fields,string source)
        {
            int fallback=Int(fields,"fps",12);
            if(!fields.ContainsKey("actions"))return fallback;
            var ms=(IDictionary<string,object>)fields["actions"];
            return ms.ContainsKey(source)?Int((IDictionary<string,object>)ms[source],"fps",fallback):fallback;
        }

        // Recheck the complete candidate before replacing the in-memory
        // animation. A bad import never destroys the last working preview.
        static void Rewrite(Pet p,Action<IDictionary<string,object>,ZipArchive> edit)
        {
            using(var source=Open(Decode(p)))
            using(var bytes=new MemoryStream()){
                using(var output=new ZipArchive(bytes,ZipArchiveMode.Create,true)){
                    var fields=ReadManifest(source);
                    edit(fields,output);
                    WriteManifest(output,fields);
                    foreach(var entry in source.Entries){
                        if(entry.Name=="" || entry.Name=="pet.json")continue;
                        using(var input=entry.Open())
                        using(var dest=output.CreateEntry(entry.Name,CompressionLevel.Fastest).Open())
                            input.CopyTo(dest);
                        if(bytes.Length>ZipLimit)throw new InvalidDataException("帧动画 ZIP 上限为 12 MiB。");
                    }
                }
                var candidate=bytes.ToArray();
                Clips.Check(candidate);
                p.Animation=Convert.ToBase64String(candidate);
                Indexes.Remove(p);
            }
        }
        internal static void Bind(Pet p,string slot,string source)
        {
            if(!Clips.AllStates.Contains(slot))throw new InvalidDataException("未知动作槽 "+slot);
            if(Source(p,slot)==(source??""))return;
            var map=Slots(p);
            if(String.IsNullOrEmpty(source))map.Remove(slot);
            else if(Lookup(p).Names.Contains(source))map[slot]=source;
            else throw new InvalidDataException("不存在片段 "+source);
            // Only the manifest changes on an audition or remap. ZipArchive
            // copies untouched compressed entries without decoding a 16 MP
            // sprite bank and without flattening an optional parent folder.
            var data=Decode(p);
            using(var bytes=new MemoryStream(data.Length+16384)){
                bytes.Write(data,0,data.Length);
                bytes.Position=0;
                using(var zip=new ZipArchive(bytes,ZipArchiveMode.Update,true)){
                    var manifest=zip.Entries.Single(e=>e.Name=="pet.json");
                    string path=manifest.FullName;
                    var fields=ReadManifest(zip);
                    if(map.Count==0)fields.Remove("slots");
                    else fields["slots"]=map;
                    manifest.Delete();
                    WriteManifest(zip,fields,path);
                }
                if(bytes.Length>ZipLimit)throw new InvalidDataException("帧动画 ZIP 上限为 12 MiB。");
                p.Animation=Convert.ToBase64String(bytes.GetBuffer(),0,(int)bytes.Length);
                Indexes.Remove(p);
            }
        }
        internal static byte[] Export(Pet p,string source)
        {
            if(!Lookup(p).Names.Contains(source))throw new InvalidDataException("请选择已有的动作片段。");
            using(var input=Open(Decode(p)))
            using(var stream=new MemoryStream()){
                var fields=ReadManifest(input);
                fields["fps"]=Fps(fields,source);
                fields.Remove("actions");
                fields.Remove("slots");
                using(var output=new ZipArchive(stream,ZipArchiveMode.Create,true)){
                    WriteManifest(output,fields);
                    Import.Add(output,"idle.png",ReadEntry(input,source+".png",PngLimit));
                }
                var result=stream.ToArray();
                Clips.Check(result);
                return result;
            }
        }
        internal static void Add(Pet p,byte[] zip,string source)
        {
            if(!Valid(source))throw new InvalidDataException("片段名用英文字母开头，限 48 位字母、数字、下划线和短横线。");
            var names=Lookup(p).Names;
            if(names.Length>=Limit || names.Contains(source,StringComparer.OrdinalIgnoreCase))
                throw new InvalidDataException("片段名重复或已达到 48 个片段的上限。");
            if(zip==null || zip.Length>ZipLimit)throw new InvalidDataException("动作包上限为 12 MiB。");
            Clips.Check(zip);
            using(var input=Open(zip)){
                if(input.Entries.Count(e=>e.Name.EndsWith(".png",StringComparison.Ordinal))!=1)
                    throw new InvalidDataException("请选择只含一张帧条的单动作 ZIP。");
                var meta=ReadManifest(input);
                var sheet=ReadEntry(input,"idle.png",PngLimit);
                Rewrite(p,(fields,output)=>{
                    if(!fields.ContainsKey("actions"))fields["actions"]=new Dictionary<string,object>();
                    var actions=(IDictionary<string,object>)fields["actions"];
                    actions[source]=new Dictionary<string,object>{{"fps",Fps(meta,"idle")}};
                    Import.Add(output,source+".png",Resize(sheet,Int(meta,"cell",128),Int(fields,"cell",128)));
                });
            }
        }
        static byte[] Resize(byte[] png,int from,int to)
        {
            if(from==to)return png;
            int width=System.Net.IPAddress.NetworkToHostOrder(BitConverter.ToInt32(png,16));
            int count=width/from;
            if(count*to>8192)throw new InvalidDataException("换算到目标画布后帧条超过 8192 像素。");
            using(var sheet=Sticker.Sheet(png,width,from))
            using(var result=new Bitmap(to*count,to,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(result))
            using(var stream=new MemoryStream()){
                g.CompositingMode=CompositingMode.SourceCopy;
                g.InterpolationMode=InterpolationMode.HighQualityBicubic;
                g.PixelOffsetMode=PixelOffsetMode.Half;
                for(int i=0;i<count;i++){
                    // Never sample a neighbour through a strip's shared edge.
                    using(var cell=sheet.Clone(new Rectangle(i*from,0,from,from),PixelFormat.Format32bppPArgb))
                        g.DrawImage(cell,new Rectangle(i*to,0,to,to));
                }
                result.Save(stream,ImageFormat.Png);
                return stream.ToArray();
            }
        }
    }
}
