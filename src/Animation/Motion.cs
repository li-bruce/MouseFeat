using System;
using System.Drawing;

namespace MouseFeat
{
    // Coordinates are physical pixels. Local drawing units are scaled exactly once.
    internal struct Pose
    {
        public double X, Y, Face, Spine, Tail, Time, Step, Run, Nap, Blink, Hit, Grip, Roll, Tuck, Dizzy;
        public int Paw, Event;
        public double Speed;
        // A pass is a short arc around the pointer, independent of walk-cycle timing.
        public double Lift, Squash, Lean, PassAge;
        public string Override, Cue;
        public float Scale;
        public static Pose Portrait(double time, float scale)
        {
            return new Pose { Face = .55, Spine = .24, Tail = .42, Time = time, Paw = 1, Scale = scale, PassAge=1 };
        }
    }

    internal sealed class Motion
    {
        const double Pi = Math.PI, Tau = 2 * Pi;
        Pose pose;
        bool started, held;
        double oldX, oldY, idle, pressX, pressY, hitAge = 1, spinAge = 1, dizzyAge = 3;
        double lastTurn = -10, lastDx, lastDy, spinSign, pending, drift;
        int reversals;
        const double PassDuration=.225;
        double passStart, passArc, passRadius;

        static double Mix(double a, double b, double rate, double dt)
        {
            return b + (a - b) * Math.Exp(-rate * dt);
        }
        static double Ease(double x)
        {
            return x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x);
        }
        static double Clamp(double x, double lo, double hi) { return Math.Max(lo, Math.Min(hi, x)); }
        static double Length(double x, double y) { return Math.Sqrt(x*x + y*y); }
        static double Turn(double a, double b, double k, double dt)
        {
            return Math.IEEERemainder(Mix(0, Math.IEEERemainder(b - a, Tau), k, dt) + a, Tau);
        }

        void DetectPass(double dx,double dy,double travel,double dt,double gap,RectangleF bounds)
        {
            double scale=pose.Scale;
            if (pose.PassAge<.37 || travel<.45*scale || travel/dt<90*scale) return;
            // Sweep the previous pointer towards the previous head. Include a short lookahead,
            // so a fast mouse can cross the whole pet between two consecutive samples.
            double hx=pose.X-oldX, hy=pose.Y-oldY;
            double along=(hx*dx+hy*dy)/travel;
            double side=Math.Abs(hx*dy-hy*dx)/travel;
            if (along<10*scale || side>22*scale || side>along*.68 ||
                along>travel+travel/dt*.115+16*scale || travel>gap*6) return;

            passStart=Math.Atan2(-hy,-hx);
            passRadius=Length(hx,hy);
            passArc=Math.IEEERemainder(Math.Atan2(dy,dx)-passStart,Tau);
            // Choose the open side of the cursor. For a head-on crossing prefer an upward leap.
            double alt=passArc>0 ? passArc-Tau : passArc+Tau;
            if (ArcCost(alt,gap,bounds)<ArcCost(passArc,gap,bounds)) passArc=alt;
            pose.PassAge=0;
        }
        double ArcCost(double arc,double gap,RectangleF bounds)
        {
            double middle=passStart+arc*.5;
            double x=oldX-Math.Cos(middle)*gap, y=oldY-Math.Sin(middle)*gap;
            double room=Math.Min(Math.Min(x-bounds.Left,bounds.Right-x),Math.Min(y-bounds.Top,bounds.Bottom-y));
            return Math.Abs(arc)-Math.Sin(middle)*.48+Math.Max(0,34-room/pose.Scale)*.17;
        }

        public Pose Advance(double x, double y, RectangleF bounds, double elapsed, float scale,
            Options opt, int clicks, int wheel, bool down, bool previewNap)
        {
            double dt = Clamp(elapsed, .00001, .1);
            double gap = 20 * scale + (15 + opt.Distance) * scale * 100 / opt.Size;
            if (!started)
            {
                started = true;
                pose = Pose.Portrait(0, scale);
                pose.X = x - gap * Math.Cos(pose.Face);
                pose.Y = y - gap * Math.Sin(pose.Face);
                oldX = x; oldY = y;
            }
            pose.Scale = scale;
            pose.Cue = null;
            pose.Time += dt;
            double dx = x - oldX, dy = y - oldY;
            double move = Length(dx, dy);
            if (opt.Gestures && !down && wheel==0 && clicks==0 && spinAge>.47)
                DetectPass(dx,dy,move,dt,gap,bounds);
            // After an idle wait, the first sample can span 66 ms. Don't skip take-off.
            pose.PassAge+=pose.PassAge==0 ? Math.Min(dt,1.0/60) : dt;
            idle = (move > .1 || down || clicks != 0 || wheel != 0) ? 0 : idle + dt;
            // Only count fast, substantial reversals. Tiny pointer jitter must never trigger a stumble.
            if (pose.Time - lastTurn > .39) reversals = 0;
            if (move > 2 * scale && move / dt > 420 * scale)
            {
                if (dx * lastDx + dy * lastDy < -.58 * move * Length(lastDx, lastDy))
                {
                    if (drift > 30 * scale && pose.Time - lastTurn > .052)
                    {
                        lastTurn = pose.Time;
                        if (++reversals >= 4 && dizzyAge > 1.65 && opt.Gestures)
                        {
                            reversals = 0; dizzyAge = 0; pose.Event++; pose.Cue="dizzy";
                        }
                    }
                    drift = 0;
                }
                drift += move; lastDx = dx; lastDy = dy;
            }
            oldX = x; oldY = y;

            hitAge += dt; spinAge += dt; dizzyAge += dt;
            if (opt.Gestures && clicks > 0)
            {
                pose.Paw = -pose.Paw; hitAge = 0; pose.Event++; pose.Cue="click";
            }
            if (down && !held) { pressX = x; pressY = y; }
            held = down;
            bool pulling = opt.Gestures && down && (pose.Grip > .15 || Length(x-pressX,y-pressY) > 4 * scale);
            pose.Grip = Mix(pose.Grip, pulling ? 1 : 0, 22, dt);
            pose.Hit = Ease(hitAge / .065) * (1 - Ease((hitAge - .07) / .23));
            if (wheel != 0 && opt.Gestures) pending = Math.Sign(wheel);
            // Coalesce trackpad bursts. Finish the current revolution before reversing.
            if (spinAge >= .47 && pending != 0)
            {
                spinSign = pending; spinAge = 0; pending = 0; pose.Event++; pose.Cue="roll";
            }
            double t = spinAge / .47;
            pose.Roll = t < 1 ? spinSign * Tau * Ease(t) : 0;
            pose.Tuck = Ease(t * 4) * (1 - Ease((t - .7) / .3));
            pose.Dizzy = Ease(dizzyAge * 9) * (1 - Ease((dizzyAge - .75) / .68));
            pose.Nap = Mix(pose.Nap, previewNap || idle > opt.Sleep ? 1 : 0, previewNap || idle > opt.Sleep ? 4 : 17, dt);
            double blinkPhase = pose.Time % 4.71;
            pose.Blink = Math.Max(pose.Nap, Math.Max(0, 1 - Math.Abs(blinkPhase - 2.16) / .095));

            double vx = x - pose.X, vy = y - pose.Y;
            double len = Length(vx, vy);
            // Direct the body into the screen at the edges, with a soft transition back to free travel.
            double margin = gap + 39 * scale;
            double edgeX = Ease((x - bounds.Right + margin) / margin) - Ease((bounds.Left + margin - x) / margin);
            double edgeY = Ease((y - bounds.Bottom + margin) / margin) - Ease((bounds.Top + margin - y) / margin);
            double edge = Math.Min(1, Length(edgeX,edgeY));
            double target = len > 2 * scale ? Math.Atan2(vy, vx) : pose.Face;
            if (move / dt > 100 * scale && len < gap * 1.45)
                target = Turn(target, Math.Atan2(dy,dx), 42, dt);
            if (edge > 0)
                target = Turn(target, Math.Atan2(edgeY,edgeX), 1, 5 * edge);
            double reach = gap - scale * (pose.Hit * 3 + pose.Grip * 4);
            double oldHeadX = pose.X, oldHeadY = pose.Y;
            double rate = 13 + .39 * opt.Response;
            double u=Clamp(pose.PassAge/PassDuration,0,1);
            double turn=Math.Sin(Math.Min(1,u/.86)*Pi*.5);
            pose.Lift=turn<1 ? Math.Sin(turn*Pi) : 0;
            pose.Squash=Ease(u/.08)*(1-Ease((u-.08)/.13))*.58+
                Ease((u-.64)/.16)*(1-Ease((u-.80)/.2));
            pose.Lean=Math.Sign(passArc)*pose.Lift;
            if (u<1)
            {
                double angle=passStart+passArc*turn;
                pose.Face=Turn(angle,target,15*Ease((u-.65)/.35),dt);
                double radius=passRadius+(reach-passRadius)*turn+pose.Lift*12*scale;
                pose.X=x-Math.Cos(pose.Face)*radius;
                pose.Y=y-Math.Sin(pose.Face)*radius;
            }
            else
            {
                pose.Face = Turn(pose.Face, target, 20 + .19 * opt.Response, dt);
                pose.X = Mix(pose.X, x - Math.Cos(pose.Face) * reach, rate, dt);
                pose.Y = Mix(pose.Y, y - Math.Sin(pose.Face) * reach, rate, dt);
            }
            pose.Spine = Turn(pose.Spine, pose.Face, 10.5+14*pose.Lift, dt);
            pose.Tail = Turn(pose.Tail, pose.Spine, 6.7+5*pose.Lift, dt);
            double lag = Length(pose.X - x, pose.Y - y);
            double leash = gap + 47 * scale;
            if (lag > leash)
            {
                pose.X = x + (pose.X - x) * leash / lag;
                pose.Y = y + (pose.Y - y) * leash / lag;
            }
            double pad = Math.Min(26 * scale, .4 * Math.Min(bounds.Width,bounds.Height));
            pose.X = Clamp(pose.X, bounds.Left+pad, bounds.Right-pad);
            pose.Y = Clamp(pose.Y, bounds.Top+pad, bounds.Bottom-pad);
            double speed = Length(pose.X - oldHeadX, pose.Y - oldHeadY) / (dt * scale);
            pose.Speed = Mix(pose.Speed, speed, 12, dt);
            pose.Run = Mix(pose.Run, Ease(speed / 125), 15, dt);
            // Stride follows distance at low speeds. Above a sprint, limit cadence to avoid strobing.
            pose.Step = (pose.Step + Math.Min(5.1, speed / 35) * Tau * dt) % Tau;
            return pose;
        }
    }
}
