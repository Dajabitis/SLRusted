namespace Weather.Contracts;

public interface IWeatherService
{
    string Current { get; }
    Task<long> SetAsync(string weather);
}
