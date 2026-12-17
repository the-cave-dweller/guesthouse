# A single, ordinary Windows form. No layered windows, DWM blur, system
# palette changes, hooks or writes to the user's profile.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms,System.Web.Extensions -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

public sealed class PlasmaStylePreview : Form {
    const string Prefix = @"Local\Guesthouse.PlasmaStyle.";
    static readonly Rectangle Apply = new Rectangle(324, 207, 124, 36);
    static readonly Rectangle Check = new Rectangle(32, 209, 212, 32);
    readonly MemoryMappedFile data;
    readonly EventWaitHandle paint, painted, stop, renew, ready;
    readonly System.Windows.Forms.Timer poll = new System.Windows.Forms.Timer();
    DateTime expires = DateTime.UtcNow.AddSeconds(20);
    Dictionary<string, Bitmap> graphics = new Dictionary<string, Bitmap>();
    Color accent, baseColor, textColor;
    string label;
    bool pressed, details = true, applied;
    public PlasmaStylePreview() {
        AutoScaleMode = AutoScaleMode.None;
        Text = "Plasma";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        DoubleBuffered = true;
        ClientSize = new Size(480,272);
        StartPosition = FormStartPosition.CenterScreen;
        data = MemoryMappedFile.CreateNew(Prefix+"data", 250004);
        paint = Signal("paint");
        painted = Signal("painted");
        stop = Signal("stop");
        renew = Signal("renew");
        ready = Signal("ready");
        poll.Tick += Tick;
        poll.Interval = 250;
        poll.Start();
    }
    static EventWaitHandle Signal(string key) {
        return new EventWaitHandle(false,EventResetMode.AutoReset,Prefix+key);
    }
    Bitmap ReadImage(string raw, int w, int h) {
        var bytes = Convert.FromBase64String(raw);
        if (bytes.Length < 33 || bytes[0]!=137 || bytes[1]!=80 || bytes[2]!=78 || bytes[3]!=71 ||
            BitConverter.ToInt32(bytes,16) != System.Net.IPAddress.HostToNetworkOrder(w) ||
            BitConverter.ToInt32(bytes,20) != System.Net.IPAddress.HostToNetworkOrder(h))
            throw new InvalidDataException();
        using (var stream = new MemoryStream(bytes))
        using (var source = new Bitmap(stream)) return new Bitmap(source);
    }
    [System.Runtime.InteropServices.DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);
    // DWM paints its own solid caption and buttons. Its colour matches
    // the actual composited edge; do not enable any backdrop or tint.
    void Caption(Color edge) {
        if (SystemInformation.HighContrast) return;
        int rgb = ColorTranslator.ToWin32(edge);
        double y = .2126*Linear(edge.R)+.7152*Linear(edge.G)+.0722*Linear(edge.B);
        int ink = y > .179 ? 0 : 0xffffff;
        if (DwmSetWindowAttribute(Handle,35,ref rgb,4) == 0)
            DwmSetWindowAttribute(Handle,36,ref ink,4);
    }
    static double Linear(double c) {
        c /= 255;
        return c <= .04045 ? c/12.92 : Math.Pow((c+.055)/1.055,2.4);
    }
    void ComposePanel(Dictionary<string,Bitmap> images) {
        using (var surface = images["surface"]) {
            Bitmap panel = new Bitmap(480,272);
            using (var g = Graphics.FromImage(panel)) {
                // A local preview backing. Its upper edge is uniform so
                // that the single-colour native title can continue it.
                using (var fill = new LinearGradientBrush(ClientRectangle, baseColor, accent, 90f))
                    g.FillRectangle(fill,ClientRectangle);
                g.DrawImageUnscaled(surface,0,0);
            }
            images["surface"] = panel;
            Caption(panel.GetPixel(240,0));
        }
    }
    void LoadStyle() {
        string raw;
        using (var input = new BinaryReader(data.CreateViewStream())) {
            int size = input.ReadInt32();
            if (size <= 0 || size > 250000) throw new InvalidDataException();
            raw = System.Text.Encoding.UTF8.GetString(input.ReadBytes(size));
        }
        var state = new JavaScriptSerializer().Deserialize<Dictionary<string,object>>(raw);
        var images = (Dictionary<string,object>)state["parts"];
        var next = new Dictionary<string,Bitmap>();
        try {
            next["surface"] = ReadImage((string)images["surface"],480,272);
            next["field"] = ReadImage((string)images["field"],416,36);
            foreach (string i in new[]{"0","1"}) {
                next["button"+i] = ReadImage((string)images["button"+i],124,36);
                next["check"+i] = ReadImage((string)images["check"+i],212,32);
            }
            foreach (string i in new[]{"30","75"})
                next["progress"+i] = ReadImage((string)images["progress"+i],416,30);
            accent = ColorTranslator.FromHtml((string)state["accent"]);
            baseColor = ColorTranslator.FromHtml((string)state["background"]);
            textColor = ColorTranslator.FromHtml((string)state["text"]);
            ComposePanel(next);
            label = "Adaptive theme";
            Text = label + "   /   " + (string)state["style"] + "   " + (string)state["theme"];
            var old = graphics; graphics = next; next = old;
        } finally { foreach (var image in next.Values) image.Dispose(); }
    }
    void Tick(object source, EventArgs args) {
        if (stop.WaitOne(0) || DateTime.UtcNow > expires) {
            poll.Stop();
            if (Visible) Close(); else Application.ExitThread();
            return;
        }
        if (renew.WaitOne(0)) expires = DateTime.UtcNow.AddSeconds(85);
        if (!paint.WaitOne(0)) return;
        try {
            LoadStyle();
            expires = DateTime.UtcNow.AddSeconds(85);
            if (!Visible) Show();
            Refresh();
            painted.Set();
        } catch (Exception) { poll.Stop(); Application.ExitThread(); }
    }
    protected override void OnPaint(PaintEventArgs e) {
        if (graphics.Count == 0) return;
        var g = e.Graphics;
        g.DrawImageUnscaled(graphics["surface"],0,0);
        using (var header = new Font(SystemFonts.MessageBoxFont.FontFamily,15,FontStyle.Bold))
            TextRenderer.DrawText(g,label,header,new Rectangle(32,19,416,40),textColor,
                TextFormatFlags.Left|TextFormatFlags.NoPrefix|TextFormatFlags.VerticalCenter);
        g.DrawImageUnscaled(graphics["field"],32,71);
        if (details) g.DrawImageUnscaled(graphics[applied?"progress75":"progress30"],32,142);
        g.DrawImageUnscaled(graphics[details?"check1":"check0"],Check.Location);
        g.DrawImageUnscaled(graphics[pressed?"button1":"button0"],Apply.Location);
    }
    protected override void OnMouseDown(MouseEventArgs e) {
        if (e.Button != MouseButtons.Left) return;
        pressed = Apply.Contains(e.Location); Invalidate();
    }
    protected override void OnMouseUp(MouseEventArgs e) {
        if (e.Button != MouseButtons.Left) return;
        if (Check.Contains(e.Location)) details = !details;
        if (pressed && Apply.Contains(e.Location)) applied = !applied;
        pressed = false; Invalidate();
    }
    protected override bool ProcessCmdKey(ref Message msg, Keys key) {
        if (key == Keys.Escape) { Close(); return true; }
        if (key == Keys.Space) { details = !details; Invalidate(); return true; }
        if (key == Keys.Enter) { applied = !applied; Invalidate(); return true; }
        return base.ProcessCmdKey(ref msg,key);
    }
    public static void RunPreview() {
        using (var preview = new PlasmaStylePreview()) {
            preview.FormClosed += delegate { Application.ExitThread(); };
            try { Application.Run(); }
            finally {
                preview.poll.Dispose();
                foreach(var image in preview.graphics.Values) image.Dispose();
                preview.data.Dispose();
                preview.stop.Dispose(); preview.renew.Dispose();
                preview.paint.Dispose(); preview.painted.Dispose();
                preview.ready.Set(); preview.ready.Dispose();
            }
        }
    }
}
'@
[PlasmaStylePreview]::RunPreview()
