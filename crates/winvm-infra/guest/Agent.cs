using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using System.Windows.Automation;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;

// Compiled by the .NET Framework compiler shipped with Windows. Keep C# 5 syntax.
internal static class Agent
{
    private const string Control = @"\\host.lan\Data\.winvm";
    private static readonly string Home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "winvm-rs");
    private static readonly object SpawnLock = new object();
    private static readonly object UiLock = new object();
    private static int active;

    private static int Main(string[] args)
    {
        try
        {
            if (args.Length == 2 && args[0] == "ui-worker")
            {
                var request = ParseJson(ReadProtocol(Path.Combine(args[1], "request.json")));
                RequireInteractiveUser(request);
                Native.SetProcessDPIAware();
                using (var output = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)))
                    output.WriteLine(Json().Serialize(DesktopUi.Execute(request)));
                return 0;
            }
            if (args.Length == 2 && args[0] == "install") { Install(args[1]); return 0; }
            if (args.Length == 3 && args[0] == "run-job")
            {
                string directory = args[1];
                byte[] key = Encoding.UTF8.GetBytes(File.ReadAllText(Path.Combine(Home, "key")).Trim());
                var request = ParseJson(ReadProtocol(args[2]));
                if (Text(request, "id") != Path.GetFileName(directory)) throw new InvalidOperationException("desktop job id does not match its directory");
                Execute(directory, request, key);
                return 0;
            }
            if (args.Length != 2 || args[0] != "serve") throw new ArgumentException("usage: Agent install KEY | Agent serve user|admin");
            bool elevated = args[1] == "admin";
            bool administrator = new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);
            if (administrator != elevated) throw new InvalidOperationException("agent account does not match its requested execution context");
            Serve(elevated);
            return 0;
        }
        catch (Exception error) { Console.Error.WriteLine(error); return 1; }
    }

    private static JavaScriptSerializer Json() { return new JavaScriptSerializer { MaxJsonLength = 1024 * 1024 }; }

    private static void WriteJson(string path, object value)
    {
        string temporary = path + "." + Guid.NewGuid().ToString("N");
        File.WriteAllText(temporary, Json().Serialize(value), new UTF8Encoding(false));
        if (File.Exists(path)) File.Replace(temporary, path, null);
        else File.Move(temporary, path);
    }

    private static byte[] ReadProtocol(string path)
    {
        using (var reader = new BinaryReader(File.OpenRead(path)))
        {
            byte[] bytes = reader.ReadBytes(1024 * 1024 + 1);
            if (bytes.Length > 1024 * 1024) throw new IOException("protocol file exceeds 1 MiB");
            return bytes;
        }
    }

    private static Dictionary<string, object> ParseJson(byte[] bytes)
    {
        return Json().Deserialize<Dictionary<string, object>>(new UTF8Encoding(false, true).GetString(bytes));
    }

    private static string Text(Dictionary<string, object> data, string name, string fallback = "")
    {
        object value;
        return data.TryGetValue(name, out value) && value != null ? Convert.ToString(value) : fallback;
    }

    private static bool Flag(Dictionary<string, object> data, string name)
    {
        object value;
        return data.TryGetValue(name, out value) && value is bool && (bool)value;
    }

    private static void Serve(bool elevated)
    {
        byte[] key = elevated ? Encoding.UTF8.GetBytes(File.ReadAllText(Path.Combine(Home, "key")).Trim()) : null;
        string instance = Guid.NewGuid().ToString("N");
        var seen = new HashSet<string>();
        while (true)
        {
            try
            {
                string session = File.ReadAllText(Path.Combine(Control, "session")).Trim();
                WriteJson(Path.Combine(Control, elevated ? "heartbeat-admin.json" : "heartbeat-user.json"),
                    new { session = session, instance = instance, uptime_ms = Native.GetTickCount64(), protocol = 3, user = WindowsIdentity.GetCurrent().Name, elevated = elevated });
                foreach (string directory in Directory.GetDirectories(Path.Combine(Control, "jobs")))
                {
                    string id = Path.GetFileName(directory);
                    if (seen.Contains(id) || !File.Exists(Path.Combine(directory, "ready")) || File.Exists(Path.Combine(directory, "result.json"))) continue;
                    byte[] payload = ReadProtocol(Path.Combine(directory, "request.json"));
                    if (elevated && !Authentic(Path.Combine(directory, "request.mac"), payload, key)) continue;
                    Dictionary<string, object> request;
                    try { request = ParseJson(payload); }
                    catch (ArgumentException) { continue; }
                    catch (InvalidOperationException) { continue; }
                    if (request == null) continue;
                    if (Flag(request, "elevated") != elevated || Text(request, "session") != session || Text(request, "id") != id) continue;
                    if (Text(request, "agent_instance") != instance)
                    {
                        Result(directory, request, "interrupted", null, null, "guest helper restarted before this request could complete");
                        continue;
                    }
                    if (Volatile.Read(ref active) >= 16) break;
                    if (File.Exists(Path.Combine(directory, "claimed")))
                    {
                        Result(directory, request, "interrupted", null, null, "guest helper restarted before the job completed");
                        continue;
                    }
                    using (new FileStream(Path.Combine(directory, "claimed"), FileMode.CreateNew, FileAccess.Write, FileShare.Read)) { }
                    seen.Add(id);
                    Interlocked.Increment(ref active);
                    ThreadPool.QueueUserWorkItem(delegate
                    {
                        try { Execute(directory, request, key); }
                        catch (Exception error)
                        {
                            try { Result(directory, request, error is OperationCanceledException ? "cancelled" : error is TimeoutException ? "timed_out" : "failed", null, null, error.Message); }
                            catch (IOException) { }
                        }
                        finally { Interlocked.Decrement(ref active); }
                    });
                }
            }
            catch (IOException error) { ReportAgentError(elevated, error); }
            catch (UnauthorizedAccessException error) { ReportAgentError(elevated, error); }
            Thread.Sleep(500);
        }
    }

    private static void ReportAgentError(bool elevated, Exception error)
    {
        try { File.WriteAllText(Path.Combine(Control, elevated ? "error-admin.txt" : "error-user.txt"), error.ToString()); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }

    private static bool Authentic(string signature, byte[] payload, byte[] key)
    {
        if (!File.Exists(signature)) return false;
        using (var hmac = new HMACSHA256(key))
        {
            string actual = BitConverter.ToString(hmac.ComputeHash(payload)).Replace("-", "").ToLowerInvariant();
            string expected = Encoding.UTF8.GetString(ReadProtocol(signature)).Trim();
            if (expected.Length != actual.Length) return false;
            int difference = 0;
            for (int i = 0; i < actual.Length; i++) difference |= expected[i] ^ actual[i];
            return difference == 0;
        }
    }

    private static bool Cancelled(string directory, Dictionary<string, object> request, byte[] key)
    {
        string path = Path.Combine(directory, "cancel");
        return File.Exists(path) && (!Flag(request, "elevated") || Authentic(path,
            Encoding.UTF8.GetBytes("cancel:" + Text(request, "session") + ":" + Text(request, "id")), key));
    }

    private static void Result(string directory, Dictionary<string, object> request, string phase, int? code, uint? pid, string error)
    {
        WriteJson(Path.Combine(directory, phase == "running" ? "running.json" : "result.json"), new {
            id = Text(request, "id"), phase = phase, exit_code = code, pid = pid,
            user = WindowsIdentity.GetCurrent().Name, elevated = Flag(request, "elevated"), error = error
        });
    }

    private static void Execute(string directory, Dictionary<string, object> request, byte[] key)
    {
        if (Cancelled(directory, request, key)) { Result(directory, request, "cancelled", null, null, null); return; }
        if (RemainingSeconds(request) <= 0) { Result(directory, request, "timed_out", null, null, "request expired before execution"); return; }
        string operation = Text(request, "operation");
        if (operation == "ui_tree" || operation == "ui_invoke" || operation == "click" || operation == "type" || operation == "key")
        {
            RequireInteractiveUser(request);
            while (!Monitor.TryEnter(UiLock, 100))
            {
                if (Cancelled(directory, request, key)) throw new OperationCanceledException("UI operation cancelled");
                if (RemainingSeconds(request) <= 0) throw new TimeoutException("UI operation timed out waiting for another UI job");
            }
            try
            {
                if (Cancelled(directory, request, key)) throw new OperationCanceledException("UI operation cancelled");
                if (RemainingSeconds(request) <= 0) throw new TimeoutException("UI operation expired before execution");
                var worker = new Dictionary<string, object>(request);
                worker["program"] = System.Reflection.Assembly.GetExecutingAssembly().Location;
                worker["arguments"] = new ArrayList { "ui-worker", directory };
                worker["desktop"] = false;
                RunProcess(directory, worker, key);
            }
            finally { Monitor.Exit(UiLock); }
            return;
        }
        if (operation == "exec") { RunProcess(directory, request, key); return; }
        if (operation == "script")
        {
            string work = WorkDirectory(request);
            try
            {
                string path = Path.Combine(work, "script.cmd");
                File.WriteAllText(path, "@chcp 65001 >nul\r\n" + Text(request, "script"), new UTF8Encoding(false));
                var arguments = new ArrayList { "/d", "/c", path };
                arguments.AddRange((ArrayList)request["arguments"]);
                request["arguments"] = arguments;
                request["program"] = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "cmd.exe");
                RunProcess(directory, request, key);
            }
            finally { Directory.Delete(work, true); }
            return;
        }
        var timer = Stopwatch.StartNew();
        Action checkpoint = delegate
        {
            if (Cancelled(directory, request, key)) throw new OperationCanceledException("transfer cancelled");
            if (timer.Elapsed.TotalSeconds >= Convert.ToDouble(request["timeout"]) || RemainingSeconds(request) <= 0) throw new TimeoutException("transfer timed out");
        };
        Result(directory, request, "running", null, null, null);
        if (operation == "send")
        {
            string work = WorkDirectory(request);
            try
            {
                string payload = Path.Combine(work, "payload");
                CopyAuthenticated(Path.Combine(directory, "payload"), payload, (Dictionary<string, object>)request["manifest"], checkpoint);
                Copy(payload, Expand(Text(request, "destination")), Flag(request, "replace"), checkpoint);
            }
            finally { Directory.Delete(work, true); }
        }
        else if (operation == "get") Copy(Expand(Text(request, "source")), Path.Combine(directory, "payload"), false, checkpoint);
        else if (operation == "screenshot")
        {
            RequireInteractiveUser(request);
            Native.SetProcessDPIAware();
            Rectangle bounds = SystemInformation.VirtualScreen;
            using (var bitmap = new Bitmap(bounds.Width, bounds.Height))
            {
                using (Graphics graphics = Graphics.FromImage(bitmap)) graphics.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size);
                bitmap.Save(Path.Combine(directory, "payload"), ImageFormat.Png);
            }
        }
        else throw new ArgumentException("unknown operation: " + operation);
        Result(directory, request, "exited", 0, null, null);
    }

    private static void RequireInteractiveUser(Dictionary<string, object> request)
    {
        if (Flag(request, "elevated") || Process.GetCurrentProcess().SessionId == 0 ||
            new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator))
            throw new InvalidOperationException("desktop operations require the signed-in standard user");
    }

    // Elevated jobs stage authenticated content under the administrator-owned directory.
    // Nothing executed or installed is reopened from the writable Samba share after verification.
    private static string WorkDirectory(Dictionary<string, object> request)
    {
        string root = Flag(request, "elevated") ? Home : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "winvm-rs");
        string path = Path.Combine(root, "work", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(path);
        return path;
    }

    private static void CopyAuthenticated(string source, string destination, Dictionary<string, object> manifest, Action checkpoint)
    {
        checkpoint();
        object children;
        if (manifest.TryGetValue("children", out children))
        {
            Directory.CreateDirectory(destination);
            foreach (var child in (Dictionary<string, object>)children)
                CopyAuthenticated(Path.Combine(source, child.Key), Path.Combine(destination, child.Key), (Dictionary<string, object>)child.Value, checkpoint);
            return;
        }
        if ((File.GetAttributes(source) & (FileAttributes.ReparsePoint | FileAttributes.Directory)) != 0) throw new IOException("transfer source is not a regular file");
        using (var input = File.OpenRead(source))
        using (var output = File.Create(destination))
        using (var hash = SHA256.Create())
        {
            var buffer = new byte[1024 * 1024];
            int count;
            while ((count = input.Read(buffer, 0, buffer.Length)) > 0)
            {
                checkpoint();
                output.Write(buffer, 0, count);
                hash.TransformBlock(buffer, 0, count, buffer, 0);
            }
            hash.TransformFinalBlock(new byte[0], 0, 0);
            string actual = BitConverter.ToString(hash.Hash).Replace("-", "").ToLowerInvariant();
            if (actual != Text(manifest, "sha256")) throw new IOException("transfer content changed after submission");
        }
    }

    private static string Expand(string path)
    {
        if (String.IsNullOrWhiteSpace(path)) throw new ArgumentException("guest path cannot be empty");
        return Environment.ExpandEnvironmentVariables(path);
    }

    private static void Copy(string source, string destination, bool replace, Action checkpoint)
    {
        destination = Path.GetFullPath(destination);
        string parent = Path.GetDirectoryName(destination);
        if (String.IsNullOrEmpty(parent)) throw new ArgumentException("cannot replace a filesystem root");
        bool exists = File.Exists(destination) || Directory.Exists(destination);
        if (exists && !replace) throw new IOException("destination already exists; use --force: " + destination);
        Directory.CreateDirectory(parent);
        string stage = destination + ".winvm-" + Guid.NewGuid().ToString("N");
        string backup = stage + ".old";
        try
        {
            CopyTree(source, stage, checkpoint);
            if (exists) Move(destination, backup);
            try { Move(stage, destination); }
            catch { if (exists) Move(backup, destination); throw; }
            if (exists) Delete(backup);
        }
        finally { if (File.Exists(stage) || Directory.Exists(stage)) Delete(stage); }
    }

    private static void CopyTree(string source, string destination, Action checkpoint)
    {
        checkpoint();
        FileAttributes attributes = File.GetAttributes(source);
        if ((attributes & FileAttributes.ReparsePoint) != 0) throw new IOException("transfers do not follow reparse points: " + source);
        if ((attributes & FileAttributes.Directory) == 0)
        {
            using (var input = File.OpenRead(source))
            using (var output = File.Create(destination))
            {
                var buffer = new byte[1024 * 1024];
                int count;
                while ((count = input.Read(buffer, 0, buffer.Length)) > 0) { checkpoint(); output.Write(buffer, 0, count); }
            }
            return;
        }
        Directory.CreateDirectory(destination);
        foreach (string child in Directory.GetFileSystemEntries(source)) CopyTree(child, Path.Combine(destination, Path.GetFileName(child)), checkpoint);
    }

    private static void Move(string source, string destination)
    {
        if (Directory.Exists(source)) Directory.Move(source, destination); else File.Move(source, destination);
    }

    private static void Delete(string path)
    {
        if (Directory.Exists(path)) Directory.Delete(path, true); else File.Delete(path);
    }

    // Windows parses one command-line string. Quote every argument using the CRT escaping rules.
    private static string Quote(string value)
    {
        if (value.Length > 0 && value.IndexOfAny(new[] { ' ', '\t', '\n', '\r', '"' }) < 0) return value;
        var output = new StringBuilder("\"");
        int slashes = 0;
        foreach (char c in value)
        {
            if (c == '\\') { slashes++; continue; }
            if (c == '"') output.Append('\\', slashes * 2 + 1);
            else output.Append('\\', slashes);
            output.Append(c);
            slashes = 0;
        }
        return output.Append('\\', slashes * 2).Append('"').ToString();
    }

    private static SortedDictionary<string, string> EnvironmentFor(Dictionary<string, object> request)
    {
        var environment = new SortedDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (DictionaryEntry entry in Environment.GetEnvironmentVariables()) environment[Convert.ToString(entry.Key)] = Convert.ToString(entry.Value);
        foreach (EnvironmentVariableTarget target in new[] { EnvironmentVariableTarget.Machine, EnvironmentVariableTarget.User })
        {
            foreach (DictionaryEntry entry in Environment.GetEnvironmentVariables(target))
            {
                string name = Convert.ToString(entry.Key);
                string value = Environment.ExpandEnvironmentVariables(Convert.ToString(entry.Value));
                if (target == EnvironmentVariableTarget.User && name.Equals("Path", StringComparison.OrdinalIgnoreCase)) environment[name] += ";" + value;
                else environment[name] = value;
            }
        }
        object overrides;
        if (request.TryGetValue("environment", out overrides))
            foreach (var entry in (Dictionary<string, object>)overrides) environment[entry.Key] = Convert.ToString(entry.Value);
        return environment;
    }

    private static string Executable(string program, SortedDictionary<string, string> environment, string cwd)
    {
        program = Expand(program);
        if (Path.IsPathRooted(program)) return program;
        if (program.Contains("\\") || program.Contains("/")) return Path.GetFullPath(Path.Combine(cwd, program));
        var directories = new List<string> { cwd };
        directories.AddRange(environment["PATH"].Split(';'));
        foreach (string directory in directories)
            foreach (string suffix in new[] { "", ".exe", ".com" })
            {
                string candidate = Path.Combine(directory.Trim('"'), program + suffix);
                if (File.Exists(candidate)) return candidate;
            }
        throw new FileNotFoundException("executable not found on guest PATH: " + program);
    }

    private static void RunProcess(string directory, Dictionary<string, object> request, byte[] key)
    {
        if (Flag(request, "desktop") && Flag(request, "elevated") && Process.GetCurrentProcess().SessionId == 0)
        {
            RunDesktopWorker(directory, request);
            return;
        }
        var environment = EnvironmentFor(request);
        string cwd = Expand(Text(request, "cwd", Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)));
        string program = Executable(Text(request, "program"), environment, cwd);
        var line = new StringBuilder(Quote(program));
        foreach (object argument in (ArrayList)request["arguments"]) line.Append(' ').Append(Quote(Convert.ToString(argument)));
        var block = new StringBuilder();
        foreach (var entry in environment) block.Append(entry.Key).Append('=').Append(entry.Value).Append('\0');
        block.Append('\0');
        IntPtr environmentBlock = Marshal.StringToHGlobalUni(block.ToString());
        try
        {
            using (var job = Native.CreateJobObject(IntPtr.Zero, null))
            using (var stdout = new FileStream(Path.Combine(directory, "stdout"), FileMode.Create, FileAccess.Write, FileShare.ReadWrite))
            using (var stderr = new FileStream(Path.Combine(directory, "stderr"), FileMode.Create, FileAccess.Write, FileShare.ReadWrite))
            using (var stdin = new FileStream(Path.Combine(directory, "stdin"), FileMode.Create, FileAccess.ReadWrite, FileShare.ReadWrite))
            {
                var limits = new Native.JobLimits();
                limits.BasicLimitInformation.LimitFlags = 0x2000; // Kill descendants when this job closes.
                Native.Check(Native.SetInformationJobObject(job, 9, ref limits, (uint)Marshal.SizeOf(limits)));
                var startup = new Native.StartupInfo();
                startup.cb = Marshal.SizeOf(startup);
                startup.dwFlags = 0x100;
                startup.hStdOutput = stdout.SafeFileHandle.DangerousGetHandle();
                startup.hStdError = stderr.SafeFileHandle.DangerousGetHandle();
                startup.hStdInput = stdin.SafeFileHandle.DangerousGetHandle();
                bool desktop = Flag(request, "desktop");
                startup.lpDesktop = desktop ? @"winsta0\default" : null;
                uint flags = 0x4 | 0x400 | (desktop ? 0u : 0x08000000u);
                Native.ProcessInformation process;
                lock (SpawnLock)
                {
                    foreach (IntPtr handle in new[] { startup.hStdInput, startup.hStdOutput, startup.hStdError }) Native.Check(Native.SetHandleInformation(handle, 1, 1));
                    try { process = Native.Start(program, line, flags, environmentBlock, cwd, ref startup, desktop && Flag(request, "elevated")); }
                    finally { foreach (IntPtr handle in new[] { startup.hStdInput, startup.hStdOutput, startup.hStdError }) Native.SetHandleInformation(handle, 1, 0); }
                }
                using (var handle = new Native.Handle(process.hProcess))
                using (var thread = new Native.Handle(process.hThread))
                {
                    if (!Native.AssignProcessToJobObject(job, handle)) { Native.TerminateProcess(handle, 1); throw new Win32Exception(); }
                    if (Native.ResumeThread(thread) == UInt32.MaxValue) throw new Win32Exception();
                    Result(directory, request, "running", null, process.dwProcessId, null);
                    var timer = Stopwatch.StartNew();
                    double timeout = Math.Min(Convert.ToDouble(request["timeout"]), RemainingSeconds(request));
                    string phase = "exited";
                    string error = null;
                    uint wait;
                    while ((wait = Native.WaitForSingleObject(handle, 100)) == 258)
                    {
                        if (Cancelled(directory, request, key)) { phase = "cancelled"; break; }
                        if (timer.Elapsed.TotalSeconds >= timeout) { phase = "timed_out"; break; }
                        if (stdout.Length + stderr.Length > 64 * 1024 * 1024) { phase = "failed"; error = "job output exceeded 64 MiB"; break; }
                    }
                    if (wait == UInt32.MaxValue) throw new Win32Exception();
                    uint code;
                    Native.Check(Native.GetExitCodeProcess(handle, out code));
                    job.Dispose();
                    Native.WaitForSingleObject(handle, 10000);
                    Result(directory, request, phase, phase == "exited" ? (int?)unchecked((int)code) : null, process.dwProcessId, error);
                }
            }
        }
        finally { Marshal.FreeHGlobal(environmentBlock); }
    }

    // Guest uptime is unaffected by Windows correcting its clock after a cloned disk boots.
    private static double RemainingSeconds(Dictionary<string, object> request) { return (Convert.ToDouble(request["deadline_uptime_ms"]) - Native.GetTickCount64()) / 1000.0; }

    // Handle inheritance cannot cross Windows sessions. A worker in the desktop session
    // opens the log files there and owns the actual application process tree.
    private static void RunDesktopWorker(string directory, Dictionary<string, object> request)
    {
        string work = WorkDirectory(request);
        try
        {
            // Pass the already authenticated request through administrator-owned storage.
            // Reopening shared request files here would allow replay during the handoff.
            string path = Path.Combine(work, "request.json");
            WriteJson(path, request);
            RunDesktopWorkerProcess(directory, path, request);
        }
        finally { Directory.Delete(work, true); }
    }

    private static void RunDesktopWorkerProcess(string directory, string requestPath, Dictionary<string, object> request)
    {
        string program = System.Reflection.Assembly.GetExecutingAssembly().Location;
        var line = new StringBuilder(Quote(program) + " run-job " + Quote(directory) + " " + Quote(requestPath));
        var startup = new Native.StartupInfo { cb = Marshal.SizeOf(typeof(Native.StartupInfo)), lpDesktop = @"winsta0\default" };
        using (var job = Native.CreateJobObject(IntPtr.Zero, null))
        {
            var limits = new Native.JobLimits(); limits.BasicLimitInformation.LimitFlags = 0x2000;
            Native.Check(Native.SetInformationJobObject(job, 9, ref limits, (uint)Marshal.SizeOf(limits)));
            var process = Native.Start(program, line, 0x4 | 0x08000000, IntPtr.Zero, Home, ref startup, true);
            using (var handle = new Native.Handle(process.hProcess))
            using (var thread = new Native.Handle(process.hThread))
            {
                if (!Native.AssignProcessToJobObject(job, handle)) { Native.TerminateProcess(handle, 1); throw new Win32Exception(); }
                if (Native.ResumeThread(thread) == UInt32.MaxValue) throw new Win32Exception();
                var timer = Stopwatch.StartNew();
                while (Native.WaitForSingleObject(handle, 100) == 258)
                    if (timer.Elapsed.TotalSeconds > Convert.ToDouble(request["timeout"]) + 30) throw new TimeoutException("desktop worker timed out");
                if (!File.Exists(Path.Combine(directory, "result.json"))) throw new IOException("desktop worker exited before reporting its result");
            }
        }
    }

    private static void Install(string keyPath)
    {
        if (!new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator)) throw new InvalidOperationException("run guest setup from an elevated Command Prompt");
        string key = File.ReadAllText(keyPath).Trim();
        if (key.Length != 32) throw new ArgumentException("invalid setup key");
        byte[] passwordBytes = new byte[16];
        using (var random = RandomNumberGenerator.Create()) random.GetBytes(passwordBytes);
        string password = BitConverter.ToString(passwordBytes).Replace("-", "").ToLowerInvariant();
        Run("schtasks.exe", "/End /TN WinvmUser", true);
        Run("schtasks.exe", "/End /TN WinvmAdmin", true);
        Directory.CreateDirectory(Home);
        Run("icacls.exe", Quote(Home) + " /inheritance:r /grant:r *S-1-5-18:(OI)(CI)F *S-1-5-32-544:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX");
        string executable = Path.Combine(Home, "Agent-" + Guid.NewGuid().ToString("N") + ".exe");
        File.Copy(System.Reflection.Assembly.GetExecutingAssembly().Location, executable);
        File.WriteAllText(Path.Combine(Home, "key"), key);
        Run("icacls.exe", Quote(Path.Combine(Home, "key")) + " /inheritance:r /grant:r *S-1-5-18:F *S-1-5-32-544:F");
        Run("net.exe", "user winvm " + password + " /add /y", true);
        Run("net.exe", "user winvm " + password + " /y");
        string administrators = ((NTAccount)new SecurityIdentifier("S-1-5-32-544").Translate(typeof(NTAccount))).Value;
        Run("net.exe", "localgroup " + Quote(administrators.Substring(administrators.IndexOf('\\') + 1)) + " winvm /delete", true);
        string sid = ((SecurityIdentifier)new NTAccount(Environment.MachineName, "winvm").Translate(typeof(SecurityIdentifier))).Value;
        RegisterTask("WinvmUser", sid, "InteractiveToken", "LeastPrivilege", "user", "<LogonTrigger><Enabled>true</Enabled><UserId>" + sid + "</UserId></LogonTrigger>", executable);
        RegisterTask("WinvmAdmin", "S-1-5-18", "", "HighestAvailable", "admin", "<BootTrigger><Enabled>true</Enabled></BootTrigger>", executable);
        Run("schtasks.exe", "/Delete /TN winvm-rs-runner /F", true);
        Run("schtasks.exe", "/Delete /TN winvm-rs-runner-logon /F", true);
        using (RegistryKey registry = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", true))
        {
            registry.SetValue("AutoAdminLogon", "1"); registry.SetValue("DefaultUserName", "winvm");
            registry.SetValue("DefaultDomainName", Environment.MachineName); registry.SetValue("DefaultPassword", password);
        }
        // Requests are published by the Linux host, outside Samba. Disable metadata caches
        // so the two guest contexts see new directories and atomic file replacements promptly.
        using (RegistryKey registry = Registry.LocalMachine.CreateSubKey(@"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters"))
        {
            foreach (string name in new[] { "DirectoryCacheLifetime", "FileInfoCacheLifetime", "FileNotFoundCacheLifetime" }) registry.SetValue(name, 0, RegistryValueKind.DWord);
        }
        File.Delete(keyPath);
        Console.WriteLine("Guest control installed. Restart Windows to sign in as the standard winvm user.");
    }

    private static void RegisterTask(string name, string sid, string logon, string level, string context, string trigger, string pathToExecutable)
    {
        string executable = System.Security.SecurityElement.Escape(pathToExecutable);
        string xml = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">" +
            "<Triggers>" + trigger + "</Triggers><Principals><Principal id=\"Agent\"><UserId>" + sid + "</UserId>" +
            (String.IsNullOrEmpty(logon) ? "" : "<LogonType>" + logon + "</LogonType>") + "<RunLevel>" + level + "</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>" +
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit>" +
            "<RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure></Settings><Actions Context=\"Agent\"><Exec><Command>" + executable +
            "</Command><Arguments>serve " + context + "</Arguments></Exec></Actions></Task>";
        string path = Path.Combine(Home, name + ".xml");
        File.WriteAllText(path, xml, Encoding.Unicode);
        Run("schtasks.exe", "/Create /TN " + name + " /XML " + Quote(path) + " /F");
    }

    private static void Run(string program, string arguments, bool ignoreFailure = false)
    {
        using (var process = Process.Start(new ProcessStartInfo(program, arguments) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true }))
        {
            process.StandardInput.Close();
            if (!process.WaitForExit(30000)) { process.Kill(); throw new TimeoutException(program); }
            if (!ignoreFailure && process.ExitCode != 0) throw new IOException(program + " exited " + process.ExitCode + ": " + process.StandardOutput.ReadToEnd() + process.StandardError.ReadToEnd());
        }
    }
}

internal static class DesktopUi
{
    private const int ElementLimit = 2048;
    private const int DepthLimit = 32;

    internal static object Execute(Dictionary<string, object> request)
    {
        string operation = Convert.ToString(request["operation"]);
        if (operation == "click")
        {
            Click(Convert.ToInt32(request["x"]), Convert.ToInt32(request["y"]));
            return new { action = "click" };
        }
        if (operation == "type")
        {
            string text = Convert.ToString(request["text"]);
            if (Encoding.UTF8.GetByteCount(text) > 16384 || text.IndexOf('\0') >= 0) throw new ArgumentException("invalid input text");
            text = text.Replace("\r\n", "\n").Replace('\r', '\n');
            for (int offset = 0; offset < text.Length; offset += 128)
            {
                var inputs = new List<Native.Input>();
                for (int i = offset; i < Math.Min(offset + 128, text.Length); i++)
                {
                    char character = text[i];
                    ushort key = character == '\n' ? (ushort)0x0d : character == '\t' ? (ushort)0x09 : (ushort)0;
                    inputs.Add(Keyboard(key, key == 0 ? character : (ushort)0, key == 0 ? 4u : 0u));
                    inputs.Add(Keyboard(key, key == 0 ? character : (ushort)0, key == 0 ? 6u : 2u));
                }
                Send(inputs.ToArray());
            }
            return new { action = "type" };
        }
        if (operation == "key")
        {
            var values = (ArrayList)request["keys"];
            if (values.Count < 1 || values.Count > 5) throw new ArgumentException("invalid key combination");
            var keys = new List<ushort>();
            for (int i = 0; i < values.Count; i++)
            {
                ushort key = Convert.ToUInt16(values[i]);
                bool modifier = key == 0x10 || key == 0x11 || key == 0x12 || key == 0x5b;
                bool main = key == 8 || key == 9 || key == 13 || key == 27 || (key >= 0x20 && key <= 0x28) || key == 0x2d || key == 0x2e ||
                    (key >= 0x30 && key <= 0x39) || (key >= 0x41 && key <= 0x5a) || (key >= 0x70 && key <= 0x87);
                if ((i == values.Count - 1 ? !main : !modifier) || keys.Contains(key)) throw new ArgumentException("invalid key combination");
                keys.Add(key);
            }
            var inputs = new List<Native.Input>();
            foreach (ushort key in keys) inputs.Add(Keyboard(key, 0, Extended(key)));
            keys.Reverse();
            foreach (ushort key in keys) inputs.Add(Keyboard(key, 0, Extended(key) | 2));
            Send(inputs.ToArray());
            return new { action = "key" };
        }
        object windowValue;
        string title = request.TryGetValue("window", out windowValue) ? Convert.ToString(windowValue) : "";
        if (operation == "ui_tree" && String.IsNullOrEmpty(title))
        {
            bool truncated = false;
            var elements = new List<object>();
            var walker = TreeWalker.ControlViewWalker;
            for (var element = walker.GetFirstChild(AutomationElement.RootElement); element != null; element = walker.GetNextSibling(element))
            {
                if (elements.Count == ElementLimit) { truncated = true; break; }
                elements.Add(Describe(element, 0));
            }
            return new { elements = elements, truncated = truncated };
        }
        if (String.IsNullOrEmpty(title) || title.Length > 4096) throw new ArgumentException("window title is required");
        AutomationElement window = FindWindow(title);
        if (operation == "ui_tree")
        {
            var elements = new List<object>();
            bool complete = Walk(window, delegate(AutomationElement element, int depth) { elements.Add(Describe(element, depth)); });
            return new { elements = elements, truncated = !complete };
        }
        if (operation != "ui_invoke") throw new ArgumentException("unknown UI operation: " + operation);
        string name = Convert.ToString(request["name"]);
        if (String.IsNullOrEmpty(name) || name.Length > 4096) throw new ArgumentException("element name is required");
        AutomationElement target = null;
        bool foundAll = Walk(window, delegate(AutomationElement element, int depth)
        {
            var current = element.Current;
            if (current.Name != name || !current.IsEnabled || current.IsOffscreen) return;
            if (target != null) throw new InvalidOperationException("multiple visible enabled elements have the name: " + name);
            target = element;
        });
        if (!foundAll) throw new InvalidOperationException("window tree exceeds search limits; cannot establish a unique element");
        if (target == null) throw new InvalidOperationException("visible enabled element not found: " + name);
        object pattern;
        string action;
        if (target.TryGetCurrentPattern(InvokePattern.Pattern, out pattern)) { ((InvokePattern)pattern).Invoke(); action = "invoke"; }
        else if (target.TryGetCurrentPattern(TogglePattern.Pattern, out pattern)) { ((TogglePattern)pattern).Toggle(); action = "toggle"; }
        else if (target.TryGetCurrentPattern(SelectionItemPattern.Pattern, out pattern)) { ((SelectionItemPattern)pattern).Select(); action = "select"; }
        else if (target.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out pattern)) { ((ExpandCollapsePattern)pattern).Expand(); action = "expand"; }
        else
        {
            IntPtr handle = new IntPtr(window.Current.NativeWindowHandle);
            if (Native.GetForegroundWindow() != handle && !Native.SetForegroundWindow(handle)) throw new InvalidOperationException("cannot bring target window to the foreground");
            var bounds = target.Current.BoundingRectangle;
            if (bounds.IsEmpty || bounds.Width <= 0 || bounds.Height <= 0) throw new InvalidOperationException("element has no clickable bounds");
            int x = checked((int)(bounds.Left + bounds.Width / 2));
            int y = checked((int)(bounds.Top + bounds.Height / 2));
            var hit = AutomationElement.FromPoint(new System.Windows.Point(x, y));
            var walker = TreeWalker.ControlViewWalker;
            int ancestors = 0;
            while (hit != null && !Automation.Compare(hit, target) && ancestors++ < DepthLimit) hit = walker.GetParent(hit);
            if (hit == null || !Automation.Compare(hit, target)) throw new InvalidOperationException("element center is covered by another element");
            Click(x, y);
            action = "click";
        }
        return new { action = action, window = title, name = name };
    }

    private static AutomationElement FindWindow(string title)
    {
        AutomationElement found = null;
        var walker = TreeWalker.ControlViewWalker;
        int count = 0;
        for (var element = walker.GetFirstChild(AutomationElement.RootElement); element != null; element = walker.GetNextSibling(element))
        {
            if (++count > ElementLimit) throw new InvalidOperationException("too many desktop windows");
            if (element.Current.Name != title) continue;
            if (found != null) throw new InvalidOperationException("multiple windows have the title: " + title);
            found = element;
        }
        if (found == null) throw new InvalidOperationException("window not found: " + title);
        return found;
    }

    private static bool Walk(AutomationElement root, Action<AutomationElement, int> visit)
    {
        var pending = new Stack<Tuple<AutomationElement, int>>();
        pending.Push(Tuple.Create(root, 0));
        var walker = TreeWalker.ControlViewWalker;
        int count = 0;
        bool complete = true;
        while (pending.Count > 0)
        {
            var entry = pending.Pop();
            if (++count > ElementLimit) return false;
            visit(entry.Item1, entry.Item2);
            if (entry.Item2 > 0)
            {
                var sibling = walker.GetNextSibling(entry.Item1);
                if (sibling != null) pending.Push(Tuple.Create(sibling, entry.Item2));
            }
            var child = walker.GetFirstChild(entry.Item1);
            if (child == null) continue;
            if (entry.Item2 == DepthLimit) complete = false;
            else pending.Push(Tuple.Create(child, entry.Item2 + 1));
        }
        return complete;
    }

    private static object Describe(AutomationElement element, int depth)
    {
        var current = element.Current;
        var bounds = current.BoundingRectangle;
        object rectangle = bounds.IsEmpty ? null : (object)new { x = bounds.X, y = bounds.Y, width = bounds.Width, height = bounds.Height };
        return new { name = current.Name, control_type = current.ControlType.ProgrammaticName, automation_id = current.AutomationId,
            bounds = rectangle, depth = depth, enabled = current.IsEnabled, offscreen = current.IsOffscreen };
    }

    private static uint Extended(ushort key) { return (key >= 0x21 && key <= 0x28) || key == 0x2d || key == 0x2e || key == 0x5b ? 1u : 0u; }

    private static Native.Input Keyboard(ushort key, ushort scan, uint flags)
    {
        return new Native.Input { Type = 1, Data = new Native.InputData { Keyboard = new Native.KeyboardInput { Key = key, Scan = scan, Flags = flags } } };
    }

    private static void Click(int x, int y)
    {
        Rectangle desktop = SystemInformation.VirtualScreen;
        if (!desktop.Contains(x, y)) throw new ArgumentException("click is outside the virtual desktop");
        var move = new Native.Input { Data = new Native.InputData { Mouse = new Native.MouseInput {
            X = (int)(((long)x - desktop.Left) * 65536 / desktop.Width + 32768 / desktop.Width),
            Y = (int)(((long)y - desktop.Top) * 65536 / desktop.Height + 32768 / desktop.Height), Flags = 0xc001 } } };
        Send(new[] { move,
            new Native.Input { Data = new Native.InputData { Mouse = new Native.MouseInput { Flags = 2 } } },
            new Native.Input { Data = new Native.InputData { Mouse = new Native.MouseInput { Flags = 4 } } } });
    }

    private static void Send(Native.Input[] inputs)
    {
        uint sent = Native.SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(Native.Input)));
        if (sent == inputs.Length) return;
        // A partial insertion must not leave our modifiers or mouse button held down.
        var releases = new List<Native.Input>();
        foreach (var input in inputs)
        {
            if (input.Type == 1 && (input.Data.Keyboard.Flags & 2) != 0) releases.Add(input);
            else if (input.Type == 0 && input.Data.Mouse.Flags == 4) releases.Add(input);
        }
        Native.SendInput((uint)releases.Count, releases.ToArray(), Marshal.SizeOf(typeof(Native.Input)));
        throw new InvalidOperationException("SendInput inserted " + sent + " of " + inputs.Length + " events; keep the desktop unlocked and target a standard-user app");
    }
}

internal static class Native
{
    [StructLayout(LayoutKind.Sequential)] internal struct Input { internal uint Type; internal InputData Data; }
    [StructLayout(LayoutKind.Explicit)] internal struct InputData
    {
        [FieldOffset(0)] internal MouseInput Mouse;
        [FieldOffset(0)] internal KeyboardInput Keyboard;
    }
    [StructLayout(LayoutKind.Sequential)] internal struct MouseInput { internal int X, Y; internal uint Data, Flags, Time; internal UIntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)] internal struct KeyboardInput { internal ushort Key, Scan; internal uint Flags, Time; internal UIntPtr Extra; }
    [DllImport("user32.dll", SetLastError = true)] internal static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] internal static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] internal static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] internal static extern IntPtr GetForegroundWindow();

    internal sealed class Handle : SafeHandleZeroOrMinusOneIsInvalid
    {
        public Handle() : base(true) { }
        internal Handle(IntPtr value) : base(true) { SetHandle(value); }
        protected override bool ReleaseHandle() { return CloseHandle(handle); }
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    internal struct StartupInfo
    {
        internal int cb; internal string lpReserved, lpDesktop, lpTitle;
        internal uint dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        internal short wShowWindow, cbReserved2; internal IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] internal struct ProcessInformation { internal IntPtr hProcess, hThread; internal uint dwProcessId, dwThreadId; }
    [StructLayout(LayoutKind.Sequential)] internal struct BasicLimits { internal long ProcessTime, JobTime; internal uint LimitFlags; internal UIntPtr MinimumWorkingSet, MaximumWorkingSet; internal uint ActiveProcessLimit; internal UIntPtr Affinity; internal uint Priority, Scheduling; }
    [StructLayout(LayoutKind.Sequential)] internal struct IoCounters { internal ulong ReadOperations, WriteOperations, OtherOperations, ReadBytes, WriteBytes, OtherBytes; }
    [StructLayout(LayoutKind.Sequential)] internal struct JobLimits { internal BasicLimits BasicLimitInformation; internal IoCounters Io; internal UIntPtr ProcessMemory, JobMemory, PeakProcessMemory, PeakJobMemory; }

    [DllImport("kernel32.dll", SetLastError = true)] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] internal static extern Handle CreateJobObject(IntPtr attributes, string name);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern bool SetInformationJobObject(Handle job, int infoClass, ref JobLimits info, uint length);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern bool AssignProcessToJobObject(Handle job, Handle process);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern bool TerminateProcess(Handle process, uint code);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern uint ResumeThread(Handle thread);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern uint WaitForSingleObject(Handle handle, uint milliseconds);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern bool GetExitCodeProcess(Handle process, out uint code);
    [DllImport("kernel32.dll", SetLastError = true)] internal static extern bool SetHandleInformation(IntPtr handle, uint mask, uint flags);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] private static extern bool CreateProcess(string app, StringBuilder line, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string cwd, ref StartupInfo startup, out ProcessInformation process);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] private static extern bool CreateProcessAsUser(Handle token, string app, StringBuilder line, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string cwd, ref StartupInfo startup, out ProcessInformation process);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool DuplicateTokenEx(IntPtr existing, uint access, IntPtr attributes, int level, int type, out Handle token);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SetTokenInformation(Handle token, int infoClass, ref uint value, int length);
    [DllImport("kernel32.dll")] private static extern uint WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll")] internal static extern ulong GetTickCount64();

    internal static void Check(bool success) { if (!success) throw new Win32Exception(Marshal.GetLastWin32Error()); }

    internal static ProcessInformation Start(string program, StringBuilder line, uint flags, IntPtr environment, string cwd, ref StartupInfo startup, bool systemDesktop)
    {
        ProcessInformation process;
        if (!systemDesktop || Process.GetCurrentProcess().SessionId != 0) Check(CreateProcess(program, line, IntPtr.Zero, IntPtr.Zero, true, flags, environment, cwd, ref startup, out process));
        else
        {
            Handle token;
            using (WindowsIdentity identity = WindowsIdentity.GetCurrent()) Check(DuplicateTokenEx(identity.Token, 0xF01FF, IntPtr.Zero, 2, 1, out token));
            using (token)
            {
                uint session = WTSGetActiveConsoleSessionId();
                if (session == UInt32.MaxValue) throw new InvalidOperationException("no interactive Windows session is available");
                Check(SetTokenInformation(token, 12, ref session, 4));
                Check(CreateProcessAsUser(token, program, line, IntPtr.Zero, IntPtr.Zero, false, flags, environment, cwd, ref startup, out process));
            }
        }
        return process;
    }
}
