using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // Storage is a small vector sketch, never an image of the desktop.
    // Both surfaces use the same local 0..100 coordinates in both renderers.
    internal sealed class CoatStroke
    {
        public string Area, Ink;
        public int Size;
        public int[] XY;
    }

    internal sealed class CoatStyle
    {
        public int Version=1;
        public string Eyes="round", Nose="#D16F7F", Collar="#30C09F", Charm="bell", Hat="none";
        public CoatStroke[] Strokes=new CoatStroke[0];
        internal const int Limit=32768, MaxStrokes=64, MaxPoints=2048;

        internal static bool ColorCode(string value)
        {
            return value!=null && Regex.IsMatch(value,@"\A#[0-9a-fA-F]{6}\z");
        }
        static void Validate(CoatStyle s)
        {
            if(s==null || s.Version!=1 || (s.Eyes!="round" && s.Eyes!="slit") ||
               !ColorCode(s.Nose) || !ColorCode(s.Collar) ||
               !new[]{"none","bell","bow"}.Contains(s.Charm) || !new[]{"none","flower","crown"}.Contains(s.Hat))
                throw new InvalidDataException("请检查眼型、鼻色、项圈和配饰。");
            if(s.Strokes==null || s.Strokes.Length>MaxStrokes)
                throw new InvalidDataException("手绘图层最多包含 64 笔。");
            int count=0;
            foreach(var line in s.Strokes){
                if(line==null || (line.Area!="face" && line.Area!="body") || !ColorCode(line.Ink) ||
                    line.Size<2 || line.Size>24 || line.XY==null || line.XY.Length<2 ||
                    line.XY.Length%2!=0 || (count+=line.XY.Length/2)>MaxPoints ||
                    line.XY.Any(n=>n<0 || n>100))
                    throw new InvalidDataException("请检查手绘的区域、颜色、笔宽或坐标。全图最多 2048 点。");
            }
        }
        static JavaScriptSerializer Json()
        {
            return new JavaScriptSerializer{MaxJsonLength=Limit, RecursionLimit=8};
        }
        // Never coerce AI strings, floating-point values or type metadata
        // into a .NET object. A bad patch must leave the current pet alone.
        static void Keys(IDictionary<string,object> data,Type type)
        {
            if(data==null || data.Count!=type.GetFields().Length ||
               data.Keys.Any(k=>type.GetField(k)==null))
                throw new InvalidDataException("外观文件中有缺失或未知字段。");
        }
        internal static CoatStyle Read(string text)
        {
            if(String.IsNullOrEmpty(text))return new CoatStyle();
            if(Encoding.UTF8.GetByteCount(text)>Limit)throw new InvalidDataException("手绘外观超过 32 KiB。");
            try {
                var raw=Json().DeserializeObject(text) as IDictionary<string,object>;
                Keys(raw,typeof(CoatStyle));
                var lines=Packs.Field<object[]>(raw,"Strokes");
                if(lines.Length>MaxStrokes)throw new InvalidDataException("手绘图层最多包含 64 笔。");
                var s=new CoatStyle{
                    Version=Packs.Field<int>(raw,"Version"),Eyes=Packs.Field<string>(raw,"Eyes"),
                    Nose=Packs.Field<string>(raw,"Nose"),Collar=Packs.Field<string>(raw,"Collar"),
                    Charm=Packs.Field<string>(raw,"Charm"),Hat=Packs.Field<string>(raw,"Hat"),
                    Strokes=lines.Select(line=>{
                        var data=line as IDictionary<string,object>;
                        Keys(data,typeof(CoatStroke));
                        return new CoatStroke{
                            Area=Packs.Field<string>(data,"Area"), Ink=Packs.Field<string>(data,"Ink"),
                            Size=Packs.Field<int>(data,"Size"), XY=Packs.Field<object[]>(data,"XY").Cast<int>().ToArray()
                        };
                    }).ToArray()
                };
                Validate(s);
                return s;
            }catch(InvalidDataException){throw;}
            catch(Exception ex){throw new InvalidDataException("不能读取外观文件，请检查 JSON 与坐标。",ex);}
        }
        internal static string Write(CoatStyle s)
        {
            Validate(s);
            return Json().Serialize(s);
        }
    }
}
