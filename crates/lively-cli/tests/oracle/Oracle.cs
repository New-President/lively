// Runs the real CommandLineParser 2.9.1 over upstream's CommandlineArgs.cs.
using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using CommandLine;
using static Lively.Common.CommandlineArgs;

public static class Oracle
{
    static string Esc(string s)
    {
        var b = new StringBuilder("\"");
        foreach (var c in s)
        {
            if (c == '"' || c == '\\') b.Append('\\').Append(c);
            else if (c < 0x20 || c > 0x7e) b.AppendFormat("\\u{0:x4}", (int)c);
            else b.Append(c);
        }
        return b.Append('"').ToString();
    }

    static string Value(object v)
    {
        if (v == null) return "null";
        if (v is bool b) return b ? "true" : "false";
        if (v is int i) return i.ToString();
        return Esc((string)v);
    }

    public static string Parse(string[] args)
    {
        var help = new StringWriter();
        var parser = new Parser(s => { s.HelpWriter = help; s.MaximumDisplayWidth = 80; });
        var result = parser.ParseArguments<AppOptions, SetWallpaperOptions, CustomiseWallpaperOptions, CloseWallpaperOptions, ScreenSaverOptions, SeekWallpaperOptions, ScreenshotOptions>(args);
        var o = new StringBuilder();
        result.WithParsed(x =>
        {
            var t = x.GetType();
            var verb = ((VerbAttribute)t.GetCustomAttributes(typeof(VerbAttribute), false)[0]).Name;
            o.Append("{\"ok\":true,\"verb\":").Append(Esc(verb));
            foreach (var p in t.GetProperties())
            {
                var a = p.GetCustomAttributes(typeof(OptionAttribute), false);
                if (a.Length == 0) continue;
                var v = p.GetValue(x);
                if (v != null) o.Append(",").Append(Esc(((OptionAttribute)a[0]).LongName)).Append(":").Append(Value(v));
            }
            o.Append("}");
        });
        result.WithNotParsed(errs =>
        {
            var list = new List<string>();
            foreach (var e in errs)
            {
                var name = e is NamedError n ? n.NameInfo.NameText : e is UnknownOptionError u ? u.Token : e is BadFormatTokenError f ? f.Token : e is HelpVerbRequestedError h ? (h.Verb ?? "") : "";
                list.Add(Esc(e.Tag.ToString().Replace("Error", "") + (name.Length > 0 ? ":" + name : "")));
            }
            o.Append("{\"ok\":false,\"errors\":[").Append(string.Join(",", list)).Append("]");
            var lines = help.ToString().Replace("\r", "").Split('\n');
            // Drop the heading and copyright, which name the host program.
            var skip = errs.Any(e => e.Tag == ErrorType.VersionRequestedError) ? 1 : 2;
            o.Append(",\"text\":").Append(Esc(string.Join("\n", lines.Skip(skip)))).Append("}");
        });
        return o.ToString();
    }
}
