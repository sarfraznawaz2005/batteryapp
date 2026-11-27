namespace BatteryTray;

internal static class Program
{
    private static readonly string LogPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "BatteryTray", "error.log");

    [STAThread]
    private static void Main()
    {
        // Only one copy of the app may run at a time.
        using var mutex = new Mutex(true, @"Local\BatteryTray.SingleInstance", out bool isFirst);
        if (!isFirst)
            return;

        // Write errors to error.log instead of showing the .NET error dialog, and keep running.
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
        Application.ThreadException += (_, e) => Log("Error: " + e.Exception);
        AppDomain.CurrentDomain.UnhandledException += (_, e) => Log("Fatal error: " + e.ExceptionObject);

        Log("Started");
        ApplicationConfiguration.Initialize();
        Application.Run(new TrayContext());
        Log("Exited");
    }

    private static void Log(string message)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(LogPath)!);
            // Stop at 1 MB so a repeating error cannot fill the disk.
            if (File.Exists(LogPath) && new FileInfo(LogPath).Length > 1_000_000)
                return;
            File.AppendAllText(LogPath, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {message}{Environment.NewLine}");
        }
        catch (Exception)
        {
            // Logging must never crash the app.
        }
    }
}
