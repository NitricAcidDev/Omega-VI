using System.Globalization;
using OmegaLauncher.Web;

/// Session FPS reports, with made-up log lines in the runner's form.
internal static class SessionReportTests
{
    private static readonly DateTimeOffset Began = new(2026, 1, 1, 12, 0, 0, TimeSpan.Zero);

    private static string At(int seconds) =>
        Began.AddSeconds(seconds).ToString("yyyy-MM-ddTHH:mm:ss.ffffff'Z'", CultureInfo.InvariantCulture);

    private const string Build = "2026-01-01T12:00:00.000000Z  INFO omega: build version=\"1\" build=\"test\"";

    /// The two lines of one report: the times between presents, then the frame line.
    private static string[] Report(int seconds, int frames, double total, double p99, int draws) =>
    [
        string.Create(CultureInfo.InvariantCulture,
            $"{At(seconds)}  INFO larp_gpu::host: times between presents over {frames} frames: shortest 16.0 ms, median 30.0, 95th percentile 40.0, 99th {p99:0.0}, longest 90.0; change from one to the next: median 1.0 ms, 95th percentile 2.0, largest 3.0; total interval {(long)(total * 1e6)} us"),
        $"{At(seconds)}  INFO larp_gpu::host: 33.0 fps, 30.0 ms/frame (5.0 ms preparing: copies 0.1 ms 0.2 MB), {draws} draws/frame; dropped per frame: 0 without a host pipeline",
    ];

    private static SessionLogSummary? Parse(IEnumerable<string> lines)
    {
        var parser = new SessionLogParser();
        foreach (string line in lines) parser.Add(line);
        return parser.Result();
    }

    internal static void Run(Action<bool, string> check)
    {
        // 15 reports of gameplay after a menu and the transition out of it.
        var log = new List<string> { Build };
        log.AddRange(Report(5, 300, 5, 16.8, 12));
        log.AddRange(Report(10, 60, 5, 500, 6000)); // the report that left the menu
        for (int i = 0; i < 10; i++) log.AddRange(Report(15 + i * 5, 200, 5, 30, 6000));
        for (int i = 0; i < 5; i++) log.AddRange(Report(65 + i * 5, 100, 5, 60, 6000));
        log.AddRange(Report(90, 300, 5, 16.8, 1100)); // the pause menu
        var summary = Parse(log);
        check(summary is { GameplaySeconds: 75, AverageFps: var fps } && Math.Abs(fps - 2500 / 75.0) < 0.001,
            "session report: average base FPS is all frames over all time, menus left out");
        check(summary is { FrameTime99Ms: 30, SlowestFps: 20, Partial: false },
            "session report: frame-weighted middle 99th percentile and slowest interval");
        var french = CultureInfo.CurrentCulture;
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
        check(Parse(log) is { FrameTime99Ms: 30 }, "session report: parses in any culture");
        CultureInfo.CurrentCulture = french;

        check(Parse(log.Skip(1)) is { Partial: true }, "session report: a log without its start is partial");
        check(Parse(log.Append("[logging: dropped 3 events while output was slow]")) is { Partial: true },
            "session report: dropped events make it partial");
        string whole = Report(100, 200, 5, 30, 6000)[0];
        var damaged = log.Concat(
        [
            "", "garbage", "\0\0\0", whole[..(whole.Length / 2)],
            whole.Replace("over 200", "over 99999999999999999999"),
            Report(105, 0, 5, 30, 6000)[0], Report(105, 200, 5, 30, 6000)[1],
        ]);
        check(Parse(damaged) is { GameplaySeconds: 75 }, "session report: damaged lines are ignored");
        check(Parse(log.Take(20)) is null && Parse([]) is null, "session report: under a minute of gameplay is skipped");

        var facts = Parse(log.Concat(
        [
            $"{At(1)}  INFO larp_gpu::dlss: DLSS: feature made render=1280x720 output=1920x1080 perf_quality=2 ray_reconstruction=false",
            $"{At(2)}  INFO larp_gpu::rr: DLSS: switched denoiser switches=1 to=\"Ray Reconstruction\"",
            $"{At(3)}  INFO larp_gpu::dlssfg: DLSS frame generation: on, 3 generated to each frame of the title (4x); paced",
            $"{At(4)}  INFO larp_gpu::rt: host ray tracing: on, the triangles' positions are copied into a pool mb=512",
        ]));
        var saved = new SessionSettings("Series X", "Default", "Default, quality", "Off", "Off", "On", "Off", "Off");
        check(facts?.Over(saved) is { Output: "1920x1080", Upscaler: "DLSS, quality", RayReconstruction: "On",
            FrameGeneration: "4x", RayTracing: "Hardware", RawReflections: "On" },
            "session report: the log's settings win over the saved choices");

        string folder = Path.Combine(Path.GetTempPath(), "omega-sessions-" + Guid.NewGuid().ToString("N"));
        string file = Path.Combine(folder, "session-reports.json");
        try
        {
            SessionReport One(int i) => new(Began.AddHours(i), 600, 9, 30, 40, 20, "Closed normally", "V1", saved, false);
            check(SessionHistory.Load(file).Length == 0, "session history: no file is empty");
            for (int i = 0; i < SessionHistory.Kept + 3; i++) SessionHistory.Add(file, One(i));
            var kept = SessionHistory.Load(file);
            check(kept.Length == SessionHistory.Kept && kept[0] == One(SessionHistory.Kept + 2) && kept[^1] == One(3),
                "session history: keeps the newest 100, newest first");
            check(SessionHistory.Text(kept.Take(1)).Contains("Average base FPS: 30.0"), "session history: copies as text");
            File.WriteAllText(file, "[null, {\"Start\":");
            check(SessionHistory.Load(file).Length == 0, "session history: a damaged file is empty");
            SessionHistory.Clear(file);
            check(!File.Exists(file), "session history: clear removes it");
        }
        finally { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
    }
}
