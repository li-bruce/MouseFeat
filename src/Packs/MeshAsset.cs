using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // The native loader is authoritative for scene validity, Action names,
    // duration and geometry. Never run Blender or open referenced sidecars.
    internal sealed class MeshAsset
    {
        internal const int Limit=12*1024*1024;
        internal readonly string[] Names;
        internal readonly double[] Durations;
        static readonly string[][] Aliases={
            new[]{"idle","stand","breathing","待机"},new[]{"walk","walking","走路","行走"},
            new[]{"run","running","sprint","奔跑","跑步"},new[]{"click","bark","tap","点击"},
            new[]{"drag","carry","拖动"},new[]{"roll","rolling","翻滚"},
            new[]{"dizzy","shake","摇晃"},new[]{"sleep","nap","睡眠"},
            new[]{"chase","pursuit","追赶"},new[]{"boost","dash","提速"},
            new[]{"portal","teleport","传送"},new[]{"look","lookaround","张望"},
            new[]{"stretch","伸懒腰"},new[]{"groom","wash","洗脸"},new[]{"play","pounce","扑玩"}
        };

        internal MeshAsset(byte[] report)
        {
            int end=Array.IndexOf(report,(byte)0);
            if(end<=0)throw new InvalidDataException("无法读取模型，请检查 GLB 2.0 格式及文件大小。");
            var data=(IDictionary<string,object>)new JavaScriptSerializer().DeserializeObject(Encoding.UTF8.GetString(report,0,end));
            if(data.ContainsKey("error"))throw new InvalidDataException("GLB 导入失败。"+data["error"]);
            var clips=((object[])data["clips"]).Cast<object[]>().ToArray();
            Names=clips.Select(row=>(string)row[0]).ToArray();
            Durations=clips.Select(row=>Convert.ToDouble(row[1])).ToArray();
        }

        internal static byte[] Bytes(Pet p)
        {
            if(!p.IsMesh || p.Mesh.Length>4*(Limit/3))throw new InvalidDataException("GLB 请控制在 12 MiB 内。");
            try{return Convert.FromBase64String(p.Mesh);}
            catch(FormatException ex){throw new InvalidDataException("模型数据损坏，请重新导入 GLB。",ex);}
        }

        internal static Pet Import(byte[] raw,string name)
        {
            if(raw.Length==0 || raw.Length>Limit)throw new InvalidDataException("GLB 必须非空且不超过 12 MiB。");
            var p=Packs.BuiltIns()[0].Copy();
            name=name.Trim();
            try{Packs.ValidateName(name);}
            catch(InvalidDataException){name="我的模型";}
            p.Name=name;
            using(var view=new NativePreview(raw)){
                p.Mapping=view.Catalog.Suggest(0).Write();
                view.BindMesh(p.Mapping);
            }
            p.Mesh=Convert.ToBase64String(raw);
            return p;
        }

        // Share small, immutable name lists between copies until the model data
        // leaves memory. Never cache a second decoded GLB, animation or skeleton.
        static readonly System.Runtime.CompilerServices.ConditionalWeakTable<string,string[]> clipNames=
            new System.Runtime.CompilerServices.ConditionalWeakTable<string,string[]>();
        internal static string[] Sources(Pet p)
        {
            return clipNames.GetValue(p.Mesh,key=>{
                using(var view=new NativePreview(Bytes(p)))return view.Catalog.Names;
            });
        }
        internal static void Validate(Pet p)
        {
            if(!String.IsNullOrEmpty(p.Image) || !String.IsNullOrEmpty(p.Animation))
                throw new InvalidDataException("一个作品不能同时包含 GLB 和贴纸或帧包。");
            using(var view=new NativePreview(Bytes(p))){
                view.BindMesh(p.Mapping);
                if(!String.IsNullOrEmpty(p.ActionBook) && view.Catalog.Names.Length>0 &&
                    String.IsNullOrEmpty(Bindings.Read(p.Mapping).Clips[0]))
                    throw new InvalidDataException("请在「动作列表 → 待机」选择一个动画。其他缺失动作可沿用它。");
                clipNames.GetValue(p.Mesh,key=>view.Catalog.Names);
                ActionIndex.ValidateReferences(p,view.Catalog.Names);
            }
        }

        // Multiple guesses can silently play the wrong take. Prefer exact names,
        // then a unique suffix (Armature|Dog_Run), and leave ambiguity to the artist.
        internal Bindings Suggest(int yaw)
        {
            var result=new Bindings {Yaw=yaw, Clips=new string[Aliases.Length]};
            for(int i=0;i<Aliases.Length;i++){
                string exact=Names.FirstOrDefault(n=>Aliases[i].Contains(n.ToLowerInvariant()));
                var matches=Names.Where(n=>Aliases[i].Contains(Regex.Split(n.ToLowerInvariant(),@"[\s|.:/_-]+").Last())).ToArray();
                result.Clips[i]=exact??(matches.Length==1?matches[0]:"");
            }
            if(Names.Length==1 && result.Clips.All(String.IsNullOrEmpty))result.Clips[0]=Names[0];
            return result;
        }
        internal double Seconds(string name){
            int i=Array.IndexOf(Names,name);
            return i<0?0:Durations[i];
        }

        internal sealed class Bindings
        {
            public int Version=1, Yaw;
            public string[] Clips;
            internal string Write(){return new JavaScriptSerializer().Serialize(this);}
            // Called after validation by mf_glb_map_v1 only.
            internal static Bindings Read(string json){return new JavaScriptSerializer().Deserialize<Bindings>(json);}
        }
    }
}
