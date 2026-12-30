import Foundation

let url = URL(string: CommandLine.arguments[1])!
let task = URLSession.shared.dataTask(with: url) { data, response, error in
    guard let http = response as? HTTPURLResponse, let data else {
        fatalError(String(describing: error))
    }
    print(http.statusCode)
    print(String(decoding: data, as: UTF8.self))
    exit(0)
}
task.resume()
dispatchMain()
