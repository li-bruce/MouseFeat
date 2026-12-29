using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using Fields = System.Collections.Generic.IDictionary<string,object>;

namespace MouseFeat
{
    // Import-time adapter only. The desktop process continues to load ordinary
    // pet.json + PNG strips. Source paths never enter the saved pet.
    internal sealed class AsepriteAtlas
    {
        const int MaxJson=512*1024, MaxPng=6*1024*1024, MaxZip=12*1024*1024;
        const int MaxPixels=16777216, MaxSide=8192;
        static readonly int MaxFrames=Clips.AllStates.Length*32;

        struct Cell
        {
            public Rectangle Source;
            public Point Offset;
        }
        readonly Dictionary<string,AsepriteTiming> tracks=new Dictionary<string,AsepriteTiming>();
        readonly int width,height,cell;
        readonly Cell[] frames;
        readonly string name,imagePath;

        internal static bool TryConvert(string path,out byte[] zip)
        {
            zip=null;
            // Existing .pet.json files can contain multi-MiB Base64 assets.
            // Leave those on the flat-object parser's bounded loading path.
            if(new FileInfo(path).Length>MaxJson) return false;
            string text=Packs.ReadText(path,MaxJson);
            if(!text.Contains("\"frames\"") || !text.Contains("\"meta\"")) return false;
            Fields root;
            try {
                var serializer=new JavaScriptSerializer{RecursionLimit=9,MaxJsonLength=MaxJson};
                root=serializer.DeserializeObject(text) as Fields;
            } catch(Exception ex) {
                throw new InvalidDataException("Aseprite 精灵表 JSON 无法读取，请重新导出。",ex);
            }
            if(root==null || !root.ContainsKey("frames") || !root.ContainsKey("meta")) return false;
            zip=new AsepriteAtlas(path,root).ToPack();
            return true;
        }

        AsepriteAtlas(string path,Fields root)
        {
            name=Path.GetFileNameWithoutExtension(path);
            Packs.ValidateName(name);
            Fields meta=Field<Fields>(root,"meta");
            // Never follow a path supplied by the exported file. Only open the
            // same-stem sibling of the file chosen explicitly by the user.
            imagePath=Path.ChangeExtension(Path.GetFullPath(path),".png");
            if(!String.Equals(Field<string>(meta,"image"),Path.GetFileName(imagePath),StringComparison.OrdinalIgnoreCase))
                throw Bad("请将 JSON 和 PNG 导出为同名文件，放在同一个目录。");
            Fields size=Field<Fields>(meta,"size");
            width=Number(size,"w",1,MaxSide);
            height=Number(size,"h",1,MaxSide);
            if((long)width*height>MaxPixels) throw Bad("整张精灵表最多 16 兆像素，请减小画布或调整布局。");

            object[] items=InTimelineOrder(root["frames"]);
            if(items.Length==0 || items.Length>MaxFrames)throw Bad("精灵表需要 1–"+MaxFrames+" 帧。");
            frames=new Cell[items.Length];
            var durations=new int[items.Length];
            for(int i=0;i<items.Length;i++) {
                Fields frame=items[i] as Fields;
                if(frame==null) throw Bad("第 "+(i+1)+" 帧缺少帧信息。");
                Fields source=Field<Fields>(frame,"sourceSize");
                if(i==0) cell=Number(source,"w",32,512);
                if(Field<int>(source,"w")!=cell || Field<int>(source,"h")!=cell)
                    throw Bad("每帧原画布需为相同大小的正方形，边长 32–512 像素。");
                if(frame.ContainsKey("rotated") && Field<bool>(frame,"rotated"))
                    throw Bad("请关闭旋转打包，保留原始帧方向。");
                var src=Box(Field<Fields>(frame,"frame"),width,height);
                var dst=Box(Field<Fields>(frame,"spriteSourceSize"),cell,cell);
                if(src.Size!=dst.Size)throw Bad("精灵表帧与原始裁剪范围大小不一致。");
                frames[i]=new Cell{Source=src,Offset=dst.Location};
                durations[i]=Number(frame,"duration",16,32000);
            }
            if(!meta.ContainsKey("frameTags")) throw Bad("请勾选 Tags 导出标签，至少命名一组 idle。");
            ReadTags(Field<object[]>(meta,"frameTags"),durations);
        }

        static object[] InTimelineOrder(object data)
        {
            var array=data as object[];
            if(array!=null)return array;
            // JSON Hash object iteration order is not a timeline. Accept a
            // single contiguous sequence of numbered names, e.g. 'cat 0.ase'.
            var hash=data as Fields;
            if(hash==null || hash.Count>MaxFrames)throw Bad("请导出 JSON Array 格式的帧列表。");
            if(hash.Count==1)return hash.Values.ToArray();
            var ordered=new SortedDictionary<int,object>();
            foreach(var item in hash) {
                var match=Regex.Match(item.Key,@"([0-9]{1,9})(?:\.[^.0-9]+)?$");
                int index;
                if(!match.Success || !Int32.TryParse(match.Groups[1].Value,out index) || ordered.ContainsKey(index))
                    throw Bad("无法判断帧序。请使用 JSON Array 格式，或对 JSON Hash 的每帧连续编号。");
                ordered.Add(index,item.Value);
            }
            if(ordered.Count>0 && ordered.Keys.Last()-ordered.Keys.First()+1!=ordered.Count)
                throw Bad("帧编号不连续，请使用 JSON Array 格式重新导出。");
            return ordered.Values.ToArray();
        }

        void ReadTags(object[] tags,int[] durations)
        {
            if(tags.Length>Clips.AllStates.Length)throw Bad("每种动作只需一个标签，最多 15 组。");
            long pixels=0;
            foreach(var item in tags) {
                var tag=item as Fields;
                if(tag==null)throw Bad("标签信息不完整。");
                string key=Field<string>(tag,"name").Trim().ToLowerInvariant();
                if(!Clips.AllStates.Contains(key) || tracks.ContainsKey(key))
                    throw Bad("标签 "+key+" 未识别或重复。可用标签为 "+String.Join("、",Clips.AllStates)+"。");
                string direction=tag.ContainsKey("direction")?Field<string>(tag,"direction"):"forward";
                if(tag.ContainsKey("repeat") && !new[]{"0","1"}.Contains(Convert.ToString(tag["repeat"])))
                    throw Bad("请取消标签 "+key+" 的多次重复，循环由桌宠控制。");
                var timing=AsepriteTiming.Fit(key,Number(tag,"from",0,frames.Length-1),
                    Number(tag,"to",0,frames.Length-1),direction,durations,cell);
                pixels+=(long)cell*cell*timing.Indices.Length;
                if(pixels>MaxPixels)throw Bad("所有动作展开后合计最多 16 兆像素。");
                tracks.Add(key,timing);
            }
            if(!tracks.ContainsKey("idle"))throw Bad("请在时间轴上添加 idle 待机标签，并在导出时包含标签。");
        }

        byte[] ToPack()
        {
            var info=new FileInfo(imagePath);
            if(!info.Exists || (info.Attributes&FileAttributes.ReparsePoint)!=0)
                throw Bad("请将同名 PNG 实体文件与 JSON 放在一起。");
            if(info.Length>MaxPng)throw Bad("整张 PNG 最大为 6 MiB。");
            var actions=tracks.ToDictionary(k=>k.Key,k=>new {fps=k.Value.Fps});
            string json=new JavaScriptSerializer().Serialize(new {version=1,name=name,cell=cell,actions=actions});
            using(var output=new MemoryStream()) {
                using(var atlas=Sticker.Sheet(Packs.ReadBytes(imagePath,MaxPng),width,height))
                using(var zip=new ZipArchive(output,ZipArchiveMode.Create,true)) {
                    Import.Add(zip,"pet.json",Encoding.UTF8.GetBytes(json));
                    foreach(var track in tracks) {
                        Import.Add(zip,track.Key+".png",Strip(atlas,track.Value.Indices));
                        if(output.Length>MaxZip)throw Bad("转换后的动画包超过 12 MiB。");
                    }
                }
                // Import.FromBytes runs the same Clips.Check as the normal
                // folder importer, including alpha and empty-frame checks.
                return output.ToArray();
            }
        }

        byte[] Strip(Bitmap atlas,int[] order)
        {
            using(var strip=new Bitmap(order.Length*cell,cell,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(strip))
            using(var png=new MemoryStream()) {
                g.CompositingMode=CompositingMode.SourceCopy;
                g.InterpolationMode=InterpolationMode.NearestNeighbor;
                g.PixelOffsetMode=PixelOffsetMode.Half;
                for(int i=0;i<order.Length;i++) {
                    Cell frame=frames[order[i]];
                    var dest=new Rectangle(i*cell+frame.Offset.X,frame.Offset.Y,frame.Source.Width,frame.Source.Height);
                    g.DrawImage(atlas,dest,frame.Source,GraphicsUnit.Pixel);
                }
                strip.Save(png,ImageFormat.Png);
                if(png.Length>MaxPng)throw Bad("单个动作展开后超过 6 MiB。");
                return png.ToArray();
            }
        }

        static Rectangle Box(Fields value,int width,int height)
        {
            int x=Number(value,"x",0,width-1),y=Number(value,"y",0,height-1);
            return new Rectangle(x,y,Number(value,"w",1,width-x),Number(value,"h",1,height-y));
        }
        static int Number(Fields fields,string key,int min,int max)
        {
            int value=Field<int>(fields,key);
            if(value<min || value>max)throw Bad(key+" 超出范围，应为 "+min+"–"+max+"。");
            return value;
        }
        static T Field<T>(Fields fields,string key)
        {
            object value;
            if(!fields.TryGetValue(key,out value) || !(value is T))throw Bad("请检查导出字段 "+key+"。");
            return (T)value;
        }
        static InvalidDataException Bad(string message) { return new InvalidDataException("Aseprite  "+message); }
    }
}
