using System.Globalization;
using LabApi.Loader.Features.Yaml.CustomConverters;
using Serialization;
using UnityEngine;
using YamlDotNet.Core;
using YamlDotNet.Core.Events;
using YamlDotNet.Serialization;
using YamlDotNet.Serialization.NamingConventions;

namespace LabApi.Loader.Features.Yaml
{
    public static class YamlConfigParser
    {
        private static ISerializer? _serializer;
        private static IDeserializer? _deserializer;

        public static ISerializer Serializer => _serializer ??= new SerializerBuilder()
            .WithEmissionPhaseObjectGraphVisitor(visitor => new CommentsObjectGraphVisitor(visitor.InnerVisitor))
            .WithTypeInspector(inspector => new CommentGatheringTypeInspector(inspector))
            .WithNamingConvention(UnderscoredNamingConvention.Instance)
            .DisableAliases()
            .IgnoreFields()
            .WithTypeConverter(new CustomVectorConverter())
            .WithTypeConverter(new CustomColor32Converter())
            .WithTypeConverter(new CustomColorConverter())
            .WithTypeConverter(new CustomQuaternionConverter())
            .Build();

        public static IDeserializer Deserializer => _deserializer ??= new DeserializerBuilder()
            .WithNamingConvention(UnderscoredNamingConvention.Instance)
            .IgnoreUnmatchedProperties()
            .IgnoreFields()
            .WithTypeConverter(new CustomVectorConverter())
            .WithTypeConverter(new CustomColor32Converter())
            .WithTypeConverter(new CustomColorConverter())
            .WithTypeConverter(new CustomQuaternionConverter())
            .Build();

        /// <summary>Both remember the types they have seen, which keeps unloaded plugins in memory.</summary>
        internal static void Forget()
        {
            _serializer = null;
            _deserializer = null;
        }
    }

    /// <summary>A mapping of named numbers, such as <c>x: 1</c>.</summary>
    internal static class Numbers
    {
        public static float[] Read(IParser parser, string names)
        {
            var values = new float[names.Length];
            parser.Consume<MappingStart>();
            while (!parser.TryConsume<MappingEnd>(out _))
            {
                Scalar key = parser.Consume<Scalar>();
                int at = key.Value.Length == 1 ? names.IndexOf(key.Value[0]) : -1;
                if (at < 0)
                    throw new YamlException(key.Start, key.End, $"Expected one of {string.Join(", ", names.ToCharArray())}, not '{key.Value}'");
                values[at] = float.Parse(parser.Consume<Scalar>().Value, CultureInfo.InvariantCulture);
            }
            return values;
        }

        public static void Write(IEmitter emitter, string names, params float[] values)
        {
            emitter.Emit(new MappingStart());
            for (int i = 0; i < names.Length; i++)
            {
                emitter.Emit(new Scalar(names[i].ToString()));
                emitter.Emit(new Scalar(values[i].ToString(CultureInfo.InvariantCulture)));
            }
            emitter.Emit(new MappingEnd());
        }
    }
}

namespace LabApi.Loader.Features.Yaml.CustomConverters
{
    public class CustomVectorConverter : IYamlTypeConverter
    {
        public bool Accepts(Type type) => type == typeof(Vector2) || type == typeof(Vector3) || type == typeof(Vector4);

        public object? ReadYaml(IParser parser, Type type)
        {
            float[] v = Numbers.Read(parser, type == typeof(Vector2) ? "xy" : type == typeof(Vector3) ? "xyz" : "xyzw");
            return v.Length switch
            {
                2 => new Vector2(v[0], v[1]),
                3 => new Vector3(v[0], v[1], v[2]),
                _ => new Vector4(v[0], v[1], v[2], v[3]),
            };
        }

        public void WriteYaml(IEmitter emitter, object? value, Type type)
        {
            switch (value)
            {
                case Vector2 v: Numbers.Write(emitter, "xy", v.x, v.y); break;
                case Vector3 v: Numbers.Write(emitter, "xyz", v.x, v.y, v.z); break;
                case Vector4 v: Numbers.Write(emitter, "xyzw", v.x, v.y, v.z, v.w); break;
            }
        }
    }

    public class CustomColorConverter : IYamlTypeConverter
    {
        public bool Accepts(Type type) => type == typeof(Color);

        public object? ReadYaml(IParser parser, Type type)
        {
            float[] v = Numbers.Read(parser, "rgba");
            return new Color(v[0], v[1], v[2], v[3]);
        }

        public void WriteYaml(IEmitter emitter, object? value, Type type)
        {
            Color color = value is Color given ? given : new Color(1, 1, 1);
            Numbers.Write(emitter, "rgba", color.r, color.g, color.b, color.a);
        }
    }

    /// <summary><c>#RRGGBB</c> or <c>#RRGGBBAA</c>.</summary>
    public class CustomColor32Converter : IYamlTypeConverter
    {
        public bool Accepts(Type type) => type == typeof(Color32);

        public object? ReadYaml(IParser parser, Type type)
        {
            Scalar text = parser.Consume<Scalar>();
            string hex = text.Value.TrimStart('#');
            if (hex.Length == 6)
                hex += "FF";
            if (hex.Length != 8 || !uint.TryParse(hex, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint rgba))
                throw new YamlException(text.Start, text.End, $"'{text.Value}' is not a color such as #FF8800");
            return new Color32((byte)(rgba >> 24), (byte)(rgba >> 16), (byte)(rgba >> 8), (byte)rgba);
        }

        public void WriteYaml(IEmitter emitter, object? value, Type type)
        {
            Color32 color = value is Color32 given ? given : new Color32(255, 255, 255, 255);
            emitter.Emit(new Scalar($"#{color.r:X2}{color.g:X2}{color.b:X2}{color.a:X2}"));
        }
    }

    /// <summary>Angles in degrees around x, y and z, as Unity's <c>Quaternion.Euler</c> takes them.</summary>
    public class CustomQuaternionConverter : IYamlTypeConverter
    {
        public bool Accepts(Type type) => type == typeof(Quaternion);

        public object? ReadYaml(IParser parser, Type type)
        {
            float[] v = Numbers.Read(parser, "xyz");
            var q = System.Numerics.Quaternion.CreateFromYawPitchRoll(
                float.DegreesToRadians(v[1]), float.DegreesToRadians(v[0]), float.DegreesToRadians(v[2]));
            return new Quaternion(q.X, q.Y, q.Z, q.W);
        }

        public void WriteYaml(IEmitter emitter, object? value, Type type)
        {
            Quaternion q = value is Quaternion given ? given : new Quaternion(0, 0, 0, 1);
            float pitch = MathF.Asin(Math.Clamp(2 * (q.w * q.x - q.y * q.z), -1, 1));
            float yaw = MathF.Atan2(2 * (q.x * q.z + q.w * q.y), 1 - 2 * (q.x * q.x + q.y * q.y));
            float roll = MathF.Atan2(2 * (q.x * q.y + q.w * q.z), 1 - 2 * (q.x * q.x + q.z * q.z));
            static float Degrees(float radians) => (float.RadiansToDegrees(radians) + 360) % 360;
            Numbers.Write(emitter, "xyz", Degrees(pitch), Degrees(yaw), Degrees(roll));
        }
    }
}
