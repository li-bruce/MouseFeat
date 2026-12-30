using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // Interaction overrides contain only event names and known actions.
    // An absent key and an explicit "none" have different meanings.
    internal static class PetBindings
    {
        internal static readonly string[] Keys={
            "Press","Single","Double","Triple","Hold","Right","Middle","WheelUp","WheelDown"
        };
        internal static readonly string[] Events={
            "左键按下","单击","双击","三连击","长按","右键按下","中键按下","滚轮向上","滚轮向下"
        };
        internal static readonly string[] Codes={
            "none","park","next","jump","idle","walk","run","click","drag","roll","dizzy","sleep",
            "look","stretch","groom","play","arch","ball","lick","focus"
        };
        internal static readonly string[] Titles={
            "禁用","固定或解除固定","切换道具","跳跃","待机","移动","冲刺","探爪 / 点击","拖动","追尾 / 翻滚","摇晃","睡眠",
            "张望","伸懒腰","洗脸","扑玩","弓背","玩球","舔毛","注视指针"
        };
        internal static IEnumerable<string> Available(bool cat)
        {
            return cat?Codes:Codes.Take(Codes.Length-ActionIndex.FelineSlots.Length);
        }
        // Packs.ObjectMap also rejects duplicate keys and nested values.
        sealed class Schema
        {
            public string Press="",Single="",Double="",Triple="",Hold="",Right="",Middle="",WheelUp="",WheelDown="";
        }
        internal static Dictionary<string,string> Read(string json)
        {
            var result=new Dictionary<string,string>(StringComparer.Ordinal);
            if(String.IsNullOrEmpty(json))return result;
            if(json.Length>1024)throw new InvalidDataException("鼠标绑定最多 1024 个字符。");
            var fields=Packs.ObjectMap(json,typeof(Schema));
            foreach(string key in Keys){
                if(!fields.ContainsKey(key))continue;
                string code=Packs.Field<string>(fields,key);
                if(!Codes.Contains(code))throw new InvalidDataException("无法识别鼠标动作 "+code);
                result[key]=code;
            }
            return result;
        }
        internal static void Validate(string json){Read(json);}
        internal static string Get(Options opt,string key)
        {
            string value;
            return Read(opt.Bindings).TryGetValue(key,out value)?value:"";
        }
        internal static void Set(Options opt,string key,string code)
        {
            if(!Keys.Contains(key))throw new InvalidDataException("无法识别鼠标事件 "+key);
            var map=Read(opt.Bindings);
            if(String.IsNullOrEmpty(code))map.Remove(key);
            else if(Codes.Contains(code))map[key]=code;
            else throw new InvalidDataException("无法识别鼠标动作 "+code);
            opt.Bindings=map.Count==0?"":new JavaScriptSerializer().Serialize(map);
        }
    }
}
