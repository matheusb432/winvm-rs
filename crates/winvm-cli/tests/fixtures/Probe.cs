using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

internal static class Probe
{
    private static int Main(string[] args)
    {
        Console.OutputEncoding = new UTF8Encoding(false);
        if (args[0] == "args")
        {
            var values = new string[args.Length - 1];
            Array.Copy(args, 1, values, 0, values.Length);
            Console.WriteLine(new JavaScriptSerializer().Serialize(values));
        }
        else if (args[0] == "exit") { Console.WriteLine("stdout marker"); Console.Error.WriteLine("stderr marker"); return 7; }
        else if (args[0] == "child") { Thread.Sleep(120000); }
        else if (args[0] == "tree" || args[0] == "orphan")
        {
            using (var child = Process.Start(new ProcessStartInfo(System.Reflection.Assembly.GetExecutingAssembly().Location, "child") { UseShellExecute = false, CreateNoWindow = true }))
            {
                Console.WriteLine(child.Id);
                Console.Out.Flush();
                if (args[0] == "tree") Thread.Sleep(120000);
            }
        }
        else if (args[0] == "gui")
        {
            Application.Run(new Form { Text = "winvm-rs desktop smoke test", Width = 600, Height = 300 });
        }
        else if (args[0] == "server")
        {
            var listener = new TcpListener(IPAddress.Any, 8080);
            listener.Start();
            Console.WriteLine("listening on 8080"); Console.Out.Flush();
            while (true)
            {
                using (var client = listener.AcceptTcpClient())
                using (var stream = client.GetStream())
                {
                    byte[] buffer = new byte[4096]; stream.Read(buffer, 0, buffer.Length);
                    byte[] response = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\nwinvm-daemon");
                    stream.Write(response, 0, response.Length);
                }
            }
        }
        return 0;
    }
}
