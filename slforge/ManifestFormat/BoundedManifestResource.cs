using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace SLForge.ManifestFormat;

// Compiled into Host and tooling without introducing a runtime shared assembly.
internal static class BoundedManifestResource
{
    internal const string ResourceName = "SLForge.plugin.json";
    internal const int MaxManifestBytes = 64 * 1024;
    internal const int MaxImageBytes = 128 * 1024 * 1024;
    internal const int MaxManagedMetadataBytes = 16 * 1024 * 1024;
    internal const int MaxManagedResourceBytes = 32 * 1024 * 1024;
    internal const int MaxResourceRows = 4096;

    internal static byte[]? Read(Stream image)
    {
        ArgumentNullException.ThrowIfNull(image);
        if (!image.CanRead || !image.CanSeek || image.Position != 0 ||
            image.Length <= 0 || image.Length > MaxImageBytes)
            throw new InvalidDataException("Embedded manifest PE input is not a bounded readable image.");
        try
        {
            using var pe = new PEReader(image, PEStreamOptions.LeaveOpen);
            var cli = pe.PEHeaders.CorHeader;
            if (cli is null)
                return null; // A valid unmanaged PE has no CLI header.
            if (!pe.HasMetadata || cli.MetadataDirectory.RelativeVirtualAddress <= 0
                || cli.MetadataDirectory.Size <= 0 || cli.MetadataDirectory.Size > MaxManagedMetadataBytes)
                throw new InvalidDataException("CLI header has missing or unbounded managed metadata.");

            var metadata = pe.GetMetadataReader(MetadataReaderOptions.None);
            if (!metadata.IsAssembly)
                throw new InvalidDataException("An embedded plugin entry must be an assembly, not a netmodule.");
            if (metadata.ManifestResources.Count > MaxResourceRows)
                throw new InvalidDataException("Too many managed resources to resolve embedded manifest.");

            ManifestResourceHandle match = default;
            foreach (var handle in metadata.ManifestResources)
            {
                var row = metadata.GetManifestResource(handle);
                if (!metadata.StringComparer.Equals(row.Name, ResourceName))
                    continue;
                if (!match.IsNil)
                    throw new InvalidDataException("Duplicate exact embedded manifest resource.");
                match = handle;
            }
            if (match.IsNil)
                return null;
            var resource = metadata.GetManifestResource(match);
            if (!resource.Implementation.IsNil)
                throw new InvalidDataException("Embedded manifest must be local, not linked or forwarded.");

            var directory = cli.ResourcesDirectory;
            if (directory.RelativeVirtualAddress <= 0 || directory.Size < sizeof(int) ||
                directory.Size > MaxManagedResourceBytes || resource.Offset < 0 ||
                resource.Offset > directory.Size - sizeof(int))
                throw new InvalidDataException("Embedded manifest resource directory or offset is invalid.");

            // Read only within the CLR resources directory, not neighboring section bytes.
            var section = pe.GetSectionData(directory.RelativeVirtualAddress);
            if (section.Length < directory.Size)
                throw new InvalidDataException("Embedded manifest resource directory exceeds PE section bytes.");
            var offset = (int)resource.Offset;
            var data = section.GetReader(offset, directory.Size - offset);
            int length = data.ReadInt32();
            if (length <= 0 || length > MaxManifestBytes || length > data.RemainingBytes)
                throw new InvalidDataException("Embedded manifest payload length is out of bounds.");
            return data.ReadBytes(length);
        }
        catch (BadImageFormatException error)
        {
            throw new InvalidDataException("Invalid PE metadata while reading embedded manifest.", error);
        }
    }
}
