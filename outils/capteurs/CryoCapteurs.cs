// cryo-capteurs : petit auxiliaire qui lit les capteurs avec LibreHardwareMonitor
// et les écrit en JSON (une ligne par lecture) sur sa sortie standard.
// Cryo le lance en arrière-plan et lit ces lignes.
//
// Écrit en C# 5 pour se compiler avec le csc.exe fourni dans Windows
// (.NET Framework 4.x), sans SDK : voir construire.ps1.
//
//   cryo-capteurs.exe              une lecture par seconde, jusqu'à fermeture
//   cryo-capteurs.exe --une-fois   une seule lecture
//   cryo-capteurs.exe --periode 2000
//
// Températures CPU et ventilateurs : il faut lancer en administrateur ET avoir
// installé le pilote PawnIO (https://pawnio.eu). Le GPU se lit sans.
//
// Pilotage des ventilateurs : Cryo écrit des commandes sur l'entrée standard,
// une par ligne :
//   fixer|<identifiant du capteur Control>|<pourcentage>
//   auto|<identifiant>        rend le ventilateur à la carte mère / au GPU
//   vivant                    Cryo est toujours là
//   quitter
// Sécurité : sans nouvelle de Cryo pendant 30 s, ou quand il se ferme, tous
// les ventilateurs repassent en automatique.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Security.Principal;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;

class Actualiseur : IVisitor
{
    public void VisitComputer(IComputer computer) { computer.Traverse(this); }
    public void VisitHardware(IHardware hardware)
    {
        hardware.Update();
        foreach (IHardware sous in hardware.SubHardware) sous.Accept(this);
    }
    public void VisitSensor(ISensor sensor) { }
    public void VisitParameter(IParameter parameter) { }
}

static class Programme
{
    static string Json(string s)
    {
        if (s == null) return "null";
        var sb = new StringBuilder("\"");
        foreach (char c in s)
        {
            switch (c)
            {
                case '"': sb.Append("\\\""); break;
                case '\\': sb.Append("\\\\"); break;
                case '\n': sb.Append("\\n"); break;
                case '\r': sb.Append("\\r"); break;
                case '\t': sb.Append("\\t"); break;
                default:
                    if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                    else sb.Append(c);
                    break;
            }
        }
        return sb.Append('"').ToString();
    }

    static bool EstAdmin()
    {
        try { return new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator); }
        catch { return false; }
    }

    // PawnIO installé ? (par réflexion : le nom de la classe change selon les versions)
    static string PawnIo()
    {
        try
        {
            var asm = typeof(Computer).Assembly;
            var t = asm.GetType("LibreHardwareMonitor.KernelDriver.PawnIo.PawnIo")
                    ?? asm.GetType("LibreHardwareMonitor.PawnIo.PawnIo");
            if (t == null) return "inconnu";
            var p = t.GetProperty("IsInstalled");
            if (p == null) return "inconnu";
            return ((bool)p.GetValue(null, null)) ? "oui" : "non";
        }
        catch { return "inconnu"; }
    }

    static void Ecrire(StringBuilder sb, IHardware hw, ref bool premier)
    {
        foreach (ISensor s in hw.Sensors)
        {
            if (!premier) sb.Append(',');
            premier = false;
            sb.Append("{\"id\":").Append(Json(s.Identifier.ToString()))
              .Append(",\"materiel\":").Append(Json(hw.Name))
              .Append(",\"type_materiel\":").Append(Json(hw.HardwareType.ToString()))
              .Append(",\"nom\":").Append(Json(s.Name))
              .Append(",\"type\":").Append(Json(s.SensorType.ToString()));
            if (s.Control != null) sb.Append(",\"controle\":true");
            sb.Append(",\"valeur\":");
            if (s.Value.HasValue && !float.IsNaN(s.Value.Value) && !float.IsInfinity(s.Value.Value))
                sb.Append(s.Value.Value.ToString("0.###", CultureInfo.InvariantCulture));
            else
                sb.Append("null");
            sb.Append('}');
        }
        foreach (IHardware sous in hw.SubHardware) Ecrire(sb, sous, ref premier);
    }

    // ---- Pilotage des ventilateurs
    static readonly object verrou = new object();
    static readonly Queue<string> commandes = new Queue<string>();
    static readonly AutoResetEvent reveil = new AutoResetEvent(false);
    static readonly Dictionary<string, ISensor> pilotes = new Dictionary<string, ISensor>();
    static DateTime derniereNouvelle = DateTime.Now;
    static bool finDemandee = false;

    static void LireEntree()
    {
        try
        {
            string ligne;
            while ((ligne = Console.In.ReadLine()) != null)
            {
                lock (verrou) { commandes.Enqueue(ligne.Trim()); }
                reveil.Set();
            }
        }
        catch { }
        // Entrée fermée (Cryo parti) : tout en automatique
        lock (verrou) { commandes.Enqueue("tout_auto"); }
        reveil.Set();
    }

    static ISensor Trouver(IHardware hw, string id)
    {
        foreach (ISensor s in hw.Sensors)
            if (s.Identifier.ToString() == id) return s;
        foreach (IHardware sous in hw.SubHardware)
        {
            var r = Trouver(sous, id);
            if (r != null) return r;
        }
        return null;
    }

    static ISensor Trouver(Computer pc, string id)
    {
        foreach (IHardware hw in pc.Hardware)
        {
            var r = Trouver(hw, id);
            if (r != null) return r;
        }
        return null;
    }

    static void ToutAuto()
    {
        foreach (var s in pilotes.Values)
        {
            try { s.Control.SetDefault(); } catch { }
        }
        pilotes.Clear();
    }

    static void Appliquer(Computer pc, TextWriter sortie)
    {
        while (true)
        {
            string c;
            lock (verrou)
            {
                if (commandes.Count == 0) break;
                c = commandes.Dequeue();
            }
            if (c.Length == 0) continue;
            derniereNouvelle = DateTime.Now;
            string[] p = c.Split('|');
            try
            {
                if (p[0] == "quitter") { finDemandee = true; }
                else if (p[0] == "tout_auto") { ToutAuto(); }
                else if (p[0] == "fixer" && p.Length == 3)
                {
                    var s = Trouver(pc, p[1]);
                    float v;
                    if (s == null || s.Control == null) { sortie.WriteLine("{\"erreur\":" + Json("ventilateur introuvable : " + p[1]) + "}"); continue; }
                    if (!float.TryParse(p[2], NumberStyles.Float, CultureInfo.InvariantCulture, out v)) continue;
                    v = Math.Max(s.Control.MinSoftwareValue, Math.Min(s.Control.MaxSoftwareValue, v));
                    s.Control.SetSoftware(v);
                    pilotes[p[1]] = s;
                }
                else if (p[0] == "auto" && p.Length == 2)
                {
                    var s = Trouver(pc, p[1]);
                    if (s != null && s.Control != null) s.Control.SetDefault();
                    pilotes.Remove(p[1]);
                }
            }
            catch (Exception e)
            {
                sortie.WriteLine("{\"erreur\":" + Json("ventilateur : " + e.Message) + "}");
            }
        }
        // Plus de nouvelles de Cryo : on rend la main
        if (pilotes.Count > 0 && (DateTime.Now - derniereNouvelle).TotalSeconds > 30) ToutAuto();
    }

    static int Main(string[] args)
    {
        bool uneFois = false;
        int periode = 1000;
        for (int i = 0; i < args.Length; i++)
        {
            if (args[i] == "--une-fois") uneFois = true;
            else if (args[i] == "--periode" && i + 1 < args.Length) int.TryParse(args[++i], out periode);
        }
        if (periode < 100) periode = 100; // 0,1 s : courbes fluides, plus de processeur

        Console.OutputEncoding = new UTF8Encoding(false);
        var sortie = Console.Out;

        var pc = new Computer();
        pc.IsCpuEnabled = true;
        pc.IsGpuEnabled = true;
        pc.IsMotherboardEnabled = true;
        pc.IsControllerEnabled = true;  // pompes et contrôleurs USB (AIO…)
        pc.IsMemoryEnabled = false;     // la RAM est lue directement par Cryo
        pc.IsStorageEnabled = false;
        pc.IsNetworkEnabled = false;
        try { pc.Open(); }
        catch (Exception e)
        {
            sortie.WriteLine("{\"erreur\":" + Json("ouverture de LibreHardwareMonitor : " + e.Message) + "}");
            sortie.Flush();
            return 1;
        }

        var actualiseur = new Actualiseur();
        try
        {
            string version = typeof(Computer).Assembly.GetName().Version.ToString();
            sortie.WriteLine("{\"info\":{\"admin\":" + (EstAdmin() ? "true" : "false")
                             + ",\"pawnio\":" + Json(PawnIo()) + ",\"lhm\":" + Json(version) + "}}");
            sortie.Flush();
            if (!uneFois)
            {
                var lecteur = new Thread(LireEntree);
                lecteur.IsBackground = true;
                lecteur.Start();
            }
            while (true)
            {
                Appliquer(pc, sortie);
                if (finDemandee) break;
                pc.Accept(actualiseur);
                var sb = new StringBuilder("{\"capteurs\":[");
                bool premier = true;
                foreach (IHardware hw in pc.Hardware) Ecrire(sb, hw, ref premier);
                sb.Append("]}");
                sortie.WriteLine(sb.ToString());
                sortie.Flush();
                if (uneFois) break;
                reveil.WaitOne(periode);
            }
        }
        catch (IOException)
        {
            // Cryo s'est arrêté : le tuyau de sortie est fermé, on s'arrête aussi.
        }
        finally
        {
            ToutAuto();
            try { pc.Close(); } catch { }
        }
        return 0;
    }
}
