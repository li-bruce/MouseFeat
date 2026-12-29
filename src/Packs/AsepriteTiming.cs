using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    // Aseprite stores frame durations in milliseconds. The runtime has a
    // constant-rate timeline per action. Convert once, keeping frame boundaries
    // as close as possible without dropping any drawing or expanding past 32.
    internal sealed class AsepriteTiming
    {
        public readonly int Fps;
        public readonly int[] Indices;

        AsepriteTiming(int fps,int[] indices)
        {
            Fps=fps;
            Indices=indices;
        }

        internal static AsepriteTiming Fit(string tag,int first,int last,string direction,int[] durations,int cell)
        {
            int capacity=Math.Min(32,8192/cell);
            if(last<first || last-first+1>capacity) throw RangeError(tag);
            var order=Enumerable.Range(first,last-first+1).ToList();
            if(direction=="reverse" || direction=="pingpong_reverse") order.Reverse();
            if(direction=="pingpong" || direction=="pingpong_reverse") {
                // Endpoints occur only once per loop.
                for(int i=order.Count-2;i>0;i--) order.Add(order[i]);
            } else if(direction!="forward" && direction!="reverse") {
                throw new InvalidDataException("请检查 "+tag+" 的播放方向。建议使用 Forward。");
            }
            if(order.Count>capacity)throw RangeError(tag);

            int duration=durations[first];
            if(duration<=1000 && order.All(i=>durations[i]==duration)) {
                int fps=(int)Math.Round(1000.0/duration,MidpointRounding.AwayFromZero);
                return new AsepriteTiming(Math.Min(60,fps),order.ToArray());
            }

            // For variable timing, round cumulative deadlines rather than
            // individual durations. This avoids drift and preserves holds.
            int[] ends=new int[order.Count];
            for(int i=0;i<order.Count;i++) ends[i]=(i==0?0:ends[i-1])+durations[order[i]];
            double bestError=Double.MaxValue;
            int bestRate=0;
            for(int rate=1;rate<=60;rate++){
                int previous=0;
                double error=0;
                foreach(int ms in ends){
                    int tick=Deadline(ms,rate);
                    if(tick<=previous || tick>capacity){error=Double.MaxValue;break;}
                    error=Math.Max(error,Math.Abs(1000.0*tick/rate-ms));
                    previous=tick;
                }
                if(error<bestError){bestError=error;bestRate=rate;}
            }
            if(bestRate==0) throw new InvalidDataException(tag+" 无法在 1–60 FPS 和 "+capacity+" 格内保留全部姿势。请统一帧时长或减少帧数。");
            var output=new List<int>(capacity);
            for(int i=0;i<ends.Length;i++)
                while(output.Count<Deadline(ends[i],bestRate)) output.Add(order[i]);
            return new AsepriteTiming(bestRate,output.ToArray());
        }

        static int Deadline(int ms,int rate) { return (ms*rate+500)/1000; }
        static InvalidDataException RangeError(string key)
        {
            return new InvalidDataException(key+" 的播放范围有误。每个动作展开后最多 32 帧，横条总宽不超过 8192 像素。");
        }
    }
}
