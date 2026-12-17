using System;
using System.IO;
using System.Text;
using System.Windows.Forms;
public class OpenInPlasma {
    // Explorer can also pass a read-only media path. Verify the mount
    // process for this profile before translating its drive letter.
    static bool StreamPath(string path) {
        try {
            string[] info = File.ReadAllLines(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "stream.txt"));
            if (info.Length != 3 || info[0].Length != 2 ||
                !path.StartsWith(info[0] + "\\", StringComparison.OrdinalIgnoreCase)) return false;
            using (var p = System.Diagnostics.Process.GetProcessById(int.Parse(info[1]))) {
                return p.ProcessName.Equals("rclone", StringComparison.OrdinalIgnoreCase)
                    && p.SessionId == System.Diagnostics.Process.GetCurrentProcess().SessionId
                    && p.StartTime.ToFileTimeUtc().ToString() == info[2];
            }
        } catch { return false; }
    }
    [STAThread] public static int Main(string[] args) {
        try {
            // The system chooser may launch the registered executable by
            // path alone instead of forwarding the ProgID command switches.
            if (args.Length == 1) {
                string name = Path.GetFileNameWithoutExtension(Application.ExecutablePath);
                var match = System.Text.RegularExpressions.Regex.Match(name,
                    @"^GH\.Plasma\.[0-9a-f]{20}\.([0-9a-f]{20}|more)\z");
                if (match.Success) {
                    string tag = match.Groups[1].Value;
                    args = tag == "more" ? new [] {"--browse", args[0]} : new [] {"--app", tag, args[0]};
                }
            }
            bool browse = args.Length == 2 && args[0] == "--browse";
            bool transfer = args.Length == 2 && (args[0] == "--copy" || args[0] == "--move");
            bool app = args.Length == 3 && args[0] == "--app" &&
                System.Text.RegularExpressions.Regex.IsMatch(args[1], @"^[a-f0-9]{20}\z");
            if (!browse && !app && !transfer && args.Length != 1) throw new ArgumentException();
            string folder = File.ReadAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "channel.txt"));
            if (!System.Text.RegularExpressions.Regex.IsMatch(folder, @"^[A-Z]:\\GH-Plasma-[a-f0-9]{32}\z") ||
                !Directory.Exists(folder)) throw new IOException();
            string value = args[args.Length - 1];
            if (Path.IsPathRooted(value)) value = Path.GetFullPath(value);
            if (value.StartsWith(folder.Substring(0, 3), StringComparison.OrdinalIgnoreCase) || StreamPath(value)) {
                string path = value;
                if (!File.Exists(path)) throw new IOException();
                string mode = app ? "app/" + args[1] + "/" : browse ? "browse/" :
                    transfer ? args[0].Substring(2) + "/" : "";
                value = mode + "file/" + path.Substring(3).Replace('\\','/');
            } else if (transfer || app) {
                throw new ArgumentException();
            } else if (browse) {
                // Files outside the shared drive stay in Windows.
                if (!Path.IsPathRooted(value) || !File.Exists(value) || value.Contains("\""))
                    throw new ArgumentException();
                System.Diagnostics.Process.Start(Path.Combine(Environment.SystemDirectory, "OpenWith.exe"),
                                                "\"" + Path.GetFullPath(value) + "\"");
                return 0;
            } else if (!System.Text.RegularExpressions.Regex.IsMatch(value, @"(?i)^(https?://|mailto:)")) {
                throw new ArgumentException();
            }
            byte[] bytes = new UTF8Encoding(false, true).GetBytes(value);
            if (bytes.Length > 8192) throw new ArgumentException();
            string stem = Path.Combine(folder, Guid.NewGuid().ToString("N"));
            File.WriteAllBytes(stem + ".tmp", bytes);
            File.Move(stem + ".tmp", stem + ".txt");
            return 0;
        } catch {
            MessageBox.Show(System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "es"
                ? "Comprueba la conexión con Plasma y usa archivos de la unidad compartida o enlaces web y de correo."
                : "Check the Plasma connection. Only web and mail links and supported files on the Guesthouse shared drive can open in Plasma.", "Windows to Plasma Translation Layer");
            return 1;
        }
    }
}
