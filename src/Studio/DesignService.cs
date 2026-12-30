using System;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Threading;
using System.Security.Cryptography;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // The renderer never loads this configuration. A saved key is bound to
    // the current Windows user AND the endpoint that the user approved.
    internal sealed class DesignService
    {
        // A blank profile is offline. Never use a machine or process credential
        // implicitly, even when a provider address appears familiar.
        public string Endpoint="",Model="",Effort="",ProtectedKey="";
        internal string Token="";
        internal bool HasToken {get{return !String.IsNullOrWhiteSpace(Token);}}
        static readonly byte[] profileScope=Encoding.UTF8.GetBytes("MouseFeat.Studio.profile.v2");
        sealed class Envelope {public string ProtectedProfile="";}
        static string FileName {get{return Path.Combine(Packs.Root,"studio-api.json");}}
        static byte[] Context(string url){return Encoding.UTF8.GetBytes("MouseFeat.Studio.v1|"+url);}
        internal static string Address(string input)
        {
            Uri url;
            if(String.IsNullOrWhiteSpace(input) || !Uri.TryCreate(input.Trim(),UriKind.Absolute,out url) || url.Scheme!=Uri.UriSchemeHttps ||
                url.UserInfo!="" || url.Fragment!="" || url.Query!="" || url.IsLoopback)
                throw new InvalidDataException("请输入云端 HTTPS 地址，密钥单独填写。");
            string address=url.AbsoluteUri.TrimEnd('/');
            if(url.AbsolutePath=="/")address+="/v1";
            if(!address.EndsWith("/chat/completions",StringComparison.OrdinalIgnoreCase))
                address+="/chat/completions";
            return address;
        }
        internal static DesignService Load()
        {
            if(File.Exists(FileName))try{
                // Existing local profiles remain readable. Saving upgrades them
                // to an encrypted envelope without modifying any pet or export.
                string json=Packs.ReadText(FileName,65536);
                if(json.Contains("\"ProtectedProfile\"")){
                    var wrapped=Packs.ObjectMap(json,typeof(Envelope));
                    var bytes=Convert.FromBase64String(Packs.Field<string>(wrapped,"ProtectedProfile"));
                    json=Encoding.UTF8.GetString(ProtectedData.Unprotect(bytes,profileScope,DataProtectionScope.CurrentUser));
                }
                var fields=Packs.ObjectMap(json,typeof(DesignService));
                var config=new DesignService{Endpoint=Address(Packs.Field<string>(fields,"Endpoint")),
                    Model=Packs.Field<string>(fields,"Model"),ProtectedKey=Packs.Field<string>(fields,"ProtectedKey")};
                if(fields.ContainsKey("Effort"))config.Effort=Packs.Field<string>(fields,"Effort");
                config.ValidateProfile();
                if(config.ProtectedKey!="")try{
                    config.Token=Encoding.UTF8.GetString(ProtectedData.Unprotect(Convert.FromBase64String(config.ProtectedKey),
                        Context(config.Endpoint),DataProtectionScope.CurrentUser));
                }catch(CryptographicException){config.ProtectedKey="";}
                return config;
            }catch(IOException){}catch(UnauthorizedAccessException){}catch(InvalidDataException){}catch(ArgumentException){}catch(FormatException){}catch(InvalidOperationException){}catch(CryptographicException){}
            return new DesignService();
        }
        void ValidateProfile()
        {
            if(Endpoint.Length>1024 || Model.Length<1 || Model.Length>160 || Model.Any(char.IsControl))
                throw new InvalidDataException("请检查接口地址和模型名称。");
            if(Effort.Length>40 || Effort.Any(c=>!char.IsLetterOrDigit(c) && c!='-' && c!='_'))
                throw new InvalidDataException("推理强度可留空，或填写服务支持的值。");
        }
        internal void Save(bool remember)
        {
            Endpoint=Address(Endpoint);Model=Model.Trim();Token=Token.Trim();Effort=Effort.Trim();
            ValidateProfile();
            if(!HasToken || Token.Length>4096 || Token.Any(char.IsControl))
                throw new InvalidDataException("请填写有效的密钥。");
            ProtectedKey=remember && Token!=""?Convert.ToBase64String(ProtectedData.Protect(Encoding.UTF8.GetBytes(Token),
                Context(Endpoint),DataProtectionScope.CurrentUser)):"";
            string json=new JavaScriptSerializer().Serialize(new {Endpoint,Model,Effort,ProtectedKey});
            byte[] bytes=ProtectedData.Protect(Encoding.UTF8.GetBytes(json),profileScope,DataProtectionScope.CurrentUser);
            Packs.WriteJson(FileName,new Envelope{ProtectedProfile=Convert.ToBase64String(bytes)});
        }
        internal static void Clear()
        {
            if(File.Exists(FileName))File.Delete(FileName);
        }
        internal static string Response(string raw)
        {
            System.Collections.Generic.IDictionary<string,object> obj;
            try {obj=new JavaScriptSerializer{RecursionLimit=18}.DeserializeObject(raw) as System.Collections.Generic.IDictionary<string,object>;}
            catch(ArgumentException){throw new InvalidDataException("无法解析云端回复。");}
            catch(InvalidOperationException){throw new InvalidDataException("无法解析云端回复。");}
            if(obj==null || !obj.ContainsKey("choices"))throw new InvalidDataException("服务未返回 choices。");
            var choices=Packs.Field<object[]>(obj,"choices");
            if(choices.Length==0)throw new InvalidDataException("模型没有返回方案。");
            var choice=choices[0] as System.Collections.Generic.IDictionary<string,object>;
            if(choice==null || !choice.ContainsKey("message"))throw new InvalidDataException("服务没有返回 message。");
            var message=choice["message"] as System.Collections.Generic.IDictionary<string,object>;
            if(message==null)throw new InvalidDataException("无法读取模型回复。");
            return Packs.Field<string>(message,"content").Trim();
        }
        internal string CheckedReply(string raw)
        {
            var content=Response(raw);
            if(HasToken && content.Contains(Token))
                throw new InvalidDataException("回复包含敏感信息，已阻止显示。");
            return content;
        }
        internal string Payload(string prompt)
        {
            var data=new System.Collections.Generic.Dictionary<string,object>{
                {"model",Model},{"stream",false},{"messages",new[]{new {role="user",content=prompt}}}
            };
            if(Effort!="")data.Add("reasoning_effort",Effort);
            return new JavaScriptSerializer().Serialize(data);
        }
        internal string Request(string prompt,CancellationToken cancel)
        {
            string credential=Token;
            if(String.IsNullOrWhiteSpace(credential))throw new InvalidDataException("请先设置模型和接口密钥。");
            // The 4.x command-line compiler may select legacy TLS defaults.
            // Delegate protocol negotiation to Windows on .NET Framework 4.8.
            ServicePointManager.SecurityProtocol=SecurityProtocolType.SystemDefault;
            var request=(HttpWebRequest)WebRequest.Create(Address(Endpoint));
            request.Method="POST";request.AllowAutoRedirect=false;
            request.Timeout=request.ReadWriteTimeout=180000;
            request.ContentType="application/json; charset=utf-8";
            request.Headers[HttpRequestHeader.Authorization]="Bearer "+credential;
            var body=Encoding.UTF8.GetBytes(Payload(prompt));
            try {
                cancel.ThrowIfCancellationRequested();
                using(cancel.Register(request.Abort)){
                    using(var output=request.GetRequestStream())output.Write(body,0,body.Length);
                    using(var reply=(HttpWebResponse)request.GetResponse()){
                        if(reply.StatusCode!=HttpStatusCode.OK)throw new InvalidDataException("服务未直接返回成功响应，请检查接口地址。");
                        using(var source=reply.GetResponseStream())
                        using(var bytes=new MemoryStream()){
                            byte[] buffer=new byte[8192];int n;
                            while((n=source.Read(buffer,0,buffer.Length))!=0){
                                cancel.ThrowIfCancellationRequested();
                                if(bytes.Length+n>512*1024)throw new InvalidDataException("模型回复过大，请缩小编辑范围。");
                                bytes.Write(buffer,0,n);
                            }
                            return CheckedReply(Encoding.UTF8.GetString(bytes.ToArray()));
                        }
                    }
                }
            }catch(WebException ex){
                using(var reply=ex.Response as HttpWebResponse){
                    cancel.ThrowIfCancellationRequested();
                    throw new InvalidDataException(reply==null?"连接失败或超时，请检查接口地址。":"模型请求失败 · HTTP "+(int)reply.StatusCode+"，请检查密钥、额度和模型名。");
                }
            }
        }
    }
}
