// Stand-in for wsl.exe used by test-install.ps1 on Windows. C# 5 for the
// csc.exe that ships with .NET Framework 4. It records each argv, prints
// list.bin for --list, and answers the probe from probe.txt.
using System;
using System.IO;
using System.Text;

static class FakeWsl
{
    static int Main(string[] args)
    {
        string dir = Environment.GetEnvironmentVariable("FAKE_WSL_DIR");
        using (FileStream log = new FileStream(Path.Combine(dir, "calls.log"), FileMode.Append))
        {
            foreach (string arg in args)
            {
                byte[] bytes = Encoding.UTF8.GetBytes(arg + "\0");
                log.Write(bytes, 0, bytes.Length);
            }
            log.WriteByte(30);
            log.WriteByte(0);
        }
        Stream stdout = Console.OpenStandardOutput();
        if (args.Length > 0 && args[0] == "--list")
        {
            byte[] list = File.ReadAllBytes(Path.Combine(dir, "list.bin"));
            stdout.Write(list, 0, list.Length);
            return 0;
        }
        if (args.Length == 8 && args[0] == "--distribution" && args[2] == "--exec")
        {
            string script = Encoding.UTF8.GetString(Convert.FromBase64String(args[7]));
            File.WriteAllText(Path.Combine(dir, "last-script.sh"), script);
            if (script.Contains("wsl_probe=1"))
            {
                byte[] probe = File.ReadAllBytes(Path.Combine(dir, "probe.txt"));
                stdout.Write(probe, 0, probe.Length);
                return 0;
            }
            string code = Path.Combine(dir, "exit.txt");
            return File.Exists(code) ? int.Parse(File.ReadAllText(code).Trim()) : 0;
        }
        return args.Length > 0 && args[0] == "--echo" ? 0 : 64;
    }
}
